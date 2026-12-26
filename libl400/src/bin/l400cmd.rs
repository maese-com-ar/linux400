use std::env;
use std::ffi::CString;
use std::io::{IsTerminal, stdin, stdout};
use std::os::raw::c_char;
use std::path::Path;
use std::process::Command;
use std::process::ExitCode;

use l400::ffi_commands;

const COMMAND_BINARIES: &[&str] = &[
    "CHGJOB",
    "WRKSYSSTS",
    "WRKACTJOB",
    "WRKUSRJOB",
    "HLDJOBQ",
    "RLSJOBQ",
    "CHGJOBQ",
    "STRSBS",
    "ENDSBS",
    "CHGSBSD",
    "RCVJOB",
    "DSPJOBLOG",
    "WRKJOB",
    "WRKJOBQ",
    "WRKSBS",
    "DSPSBS",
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
    "DSPOUTQ",
    "HLDOUTQ",
    "RLSOUTQ",
    "CRTOUTQ",
    "DLTOUTQ",
    "DSPSPLF",
    "CHGSPLFA",
    "DLTSPLF",
    "PWRDWNSYS",
    "SBMJOB",
    "L400DSPCUR",
    "L400CTLCUR",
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
    "DSPFFD",
    "DSPFD",
    "DSPDBR",
    "CRTSRCPF",
    "CPYSRCF",
    "CHGPFM",
    "RMVM",
    "OVRDBF",
    "DLTOVR",
    "DSPOVR",
    "CLRPFM",
    "ADDPFM",
    "WRTPFM",
    "CRTDTAQ",
    "SNDDTAQ",
    "RCVDTAQ",
    "DSPDTAQ",
];

fn runtime_output(command: &str, response: &l400::service::Response) -> String {
    let mut output = format!("{} {}", response.code, response.message);
    if response.succeeded()
        && matches!(
            command.to_ascii_uppercase().as_str(),
            "WRKSPLF"
                | "WRKOUTQ"
                | "DSPOUTQ"
                | "HLDOUTQ"
                | "RLSOUTQ"
                | "WRKSAVF"
                | "L400DSPSESSIONLOG"
                | "WRKSBS"
                | "DSPSBS"
                | "L400WRKSBS"
                | "L400DSPSBS"
        )
    {
        for table in &response.tables {
            output.push('\n');
            output.push_str(&table.display());
        }
    }
    output
}

// Validate only the D04A journal envelope before presenting any successful rows.
// Legacy output (including history) remains on its existing path unchanged.
fn checked_runtime_output(
    command: &str,
    response: &l400::service::Response,
) -> Result<String, String> {
    if command.eq_ignore_ascii_case("L400DSPJRN") && response.succeeded() {
        l400::journal::project_response(response)
            .map(|lines| format!("CPF0000 Committed journal metadata\n{}", lines.join("\n")))
            .map_err(|e| format!("Invalid journal response: {e}"))
    } else {
        Ok(runtime_output(command, response))
    }
}

fn main() -> ExitCode {
    let invocation = match Invocation::from_env() {
        Ok(invocation) => invocation,
        Err(code) => return code,
    };

    if invocation.command != "STRSQL"
        && let Err(error) = l400::cl::validate_arguments(&invocation.args)
    {
        eprintln!("{error}");
        return ExitCode::from(2);
    }
    if let Some(mut session) = l400::service::RuntimeSession::configured() {
        return match session.command(&invocation.command, &invocation.args) {
            Ok(response) => {
                let output = match checked_runtime_output(&invocation.command, &response) {
                    Ok(text) => text,
                    Err(error) => {
                        eprintln!("{error}");
                        return ExitCode::from(1);
                    }
                };
                println!("{output}");
                // This invocation owns one complete request. Never retire the
                // inherited channel of a calling program or retry a mutation
                // whose response has already been delivered.
                if invocation.command != "SIGNOFF" && session.sign_off().is_err() {
                    eprintln!("Temporary storage retirement unconfirmed. Review the job log.");
                }
                if response.succeeded() {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::from(1)
                }
            }
            Err(error) => {
                eprintln!("CPF9898 {error}");
                ExitCode::from(1)
            }
        };
    }
    l400::ffi::clear_last_cpf();
    let exit = dispatch(&invocation.command, &invocation.args);
    if exit == ExitCode::SUCCESS && l400::ffi::l400_last_cpf_code() != 0 {
        ExitCode::from(1)
    } else {
        exit
    }
}

struct Invocation {
    command: String,
    args: Vec<String>,
}

impl Invocation {
    fn from_env() -> Result<Self, ExitCode> {
        let mut args = env::args().collect::<Vec<_>>();
        let argv0 = args
            .first()
            .and_then(|value| Path::new(value).file_name())
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "l400cmd".to_string());
        args.remove(0);

        let program = argv0.trim().to_uppercase();
        let command = if program == "L400CMD" {
            match args.first() {
                Some(command) => {
                    let command = command.trim().to_uppercase();
                    args.remove(0);
                    command
                }
                None => {
                    print_usage(None);
                    return Err(ExitCode::from(2));
                }
            }
        } else {
            program
        };

        Ok(Self { command, args })
    }
}

fn dispatch(command: &str, args: &[String]) -> ExitCode {
    match command {
        "WRKSAVF" | "SAVOBJ" | "SAVLIB" | "RSTOBJ" | "RSTLIB" | "DSPSAVF" | "L400DSPCUR"
        | "L400CTLCUR" | "CRTMNU" | "DSPMNU" | "CRTRPGPGM" | "CRTSRCPF" | "CPYSRCF" | "CHGPFM"
        | "RMVM" | "CRTCBLPGM" | "CRTCBLMOD" | "WRKUSRJOB" | "HLDJOBQ" | "RLSJOBQ" | "CHGJOBQ"
        | "DSPOUTQ" | "HLDOUTQ" | "RLSOUTQ" | "STRSBS" | "ENDSBS" | "CHGSBSD" | "RCVJOB"
        | "DSPJOBLOG" | "CHGJOB" | "WRKSBS" | "DSPSBS" | "L400WRKSBS" | "L400DSPSBS" => {
            eprintln!("CPF9898 This command requires L400_RUNTIME_SOCKET");
            ExitCode::from(1)
        }
        "RUNSQL" | "STRCMTCTL" | "COMMIT" | "ROLLBACK" | "DSPFD" | "DSPDBR" | "DSPFFD"
        | "L400DSPJRN" | "L400JRNRCV" | "OVRDBF" | "DLTOVR" | "DSPOVR" => {
            eprintln!(
                "CPF9898 This command requires L400_RUNTIME_SOCKET and the PostgreSQL profile"
            );
            ExitCode::from(1)
        }
        "WRKSYSSTS" => {
            ffi_commands::l400_wrksyssts();
            ExitCode::SUCCESS
        }
        "WRKACTJOB" => dispatch_spec(
            command,
            args,
            &["SBS", "SUBSYSTEM", "STATUS", "OPTION", "PID", "JOB"],
            ffi_commands::l400_wrkactjob_spec,
        ),
        "WRKJOB" => dispatch_spec(command, args, &["JOB", "PID"], ffi_commands::l400_wrkjob),
        "WRKJOBQ" => {
            ffi_commands::l400_wrkjobq();
            ExitCode::SUCCESS
        }
        "HLDJOB" => dispatch_spec(command, args, &["JOB", "PID"], ffi_commands::l400_hldjob),
        "RLSJOB" => dispatch_spec(command, args, &["JOB", "PID"], ffi_commands::l400_rlsjob),
        "ENDJOB" => dispatch_spec(
            command,
            args,
            &["JOB", "PID", "CONFIRM", "OPTION"],
            ffi_commands::l400_endjob,
        ),
        "WRKSYSVAL" => {
            ffi_commands::l400_wrksysval();
            ExitCode::SUCCESS
        }
        "DSPLOG" => {
            ffi_commands::l400_dsplog();
            ExitCode::SUCCESS
        }
        "DSPCMD" => dispatch_spec(command, args, &["CMD"], ffi_commands::l400_dspcmd),
        "WRKCMD" => dispatch_spec(
            command,
            args,
            &["CMD", "AUTH", "STATUS"],
            ffi_commands::l400_wrkcmd_spec,
        ),
        "CRTCMD" => dispatch_spec(
            command,
            args,
            &["CMD", "LIB", "TEXT"],
            ffi_commands::l400_crtcmd,
        ),
        "WRKUSRPRF" => dispatch_spec(
            command,
            args,
            &["USRPRF", "ACTION"],
            ffi_commands::l400_wrkusrprf,
        ),
        "WRKSPLF" => {
            ffi_commands::l400_wrksplf();
            ExitCode::SUCCESS
        }
        "WRKOUTQ" => {
            ffi_commands::l400_wrkoutq();
            ExitCode::SUCCESS
        }
        "CRTOUTQ" => dispatch_spec(
            command,
            args,
            &["OUTQ", "LIB", "TEXT", "RETAIN", "ROUTING", "STATUS"],
            ffi_commands::l400_crtoutq,
        ),
        "DLTOUTQ" => dispatch_spec(
            command,
            args,
            &["OUTQ", "LIB", "CONFIRM"],
            ffi_commands::l400_dltoutq,
        ),
        "DSPSPLF" => dispatch_spec(command, args, &["SPLF", "FILE"], ffi_commands::l400_dspsplf),
        "CHGSPLFA" => dispatch_spec(
            command,
            args,
            &["SPLF", "FILE", "STATUS", "STATE"],
            ffi_commands::l400_chgsplfa,
        ),
        "DLTSPLF" => dispatch_spec(
            command,
            args,
            &["SPLF", "FILE", "CONFIRM"],
            ffi_commands::l400_dltsplf,
        ),
        "PWRDWNSYS" => dispatch_spec(
            command,
            args,
            &["OPTION", "CONFIRM"],
            ffi_commands::l400_pwrdwnsys,
        ),
        "WRKOBJ" => dispatch_spec(
            command,
            args,
            &["OBJ", "FILTER", "OBJTYPE", "LIB"],
            ffi_commands::l400_wrkobj,
        ),
        "DLTOBJ" => dispatch_spec(
            command,
            args,
            &["OBJ", "OBJTYPE", "LIB", "CONFIRM"],
            ffi_commands::l400_dltobj,
        ),
        "CPYOBJ" => dispatch_spec(
            command,
            args,
            &["OBJ", "TOOBJ", "LIB", "TOLIB", "OBJTYPE"],
            ffi_commands::l400_cpyobj,
        ),
        "DSPOBJD" => dispatch_spec(
            command,
            args,
            &["OBJ", "OBJTYPE", "LIB"],
            ffi_commands::l400_dspobjd,
        ),
        "CHGOBJD" => dispatch_spec(
            command,
            args,
            &["OBJ", "OBJTYPE", "LIB", "TEXT", "OBJATTR"],
            ffi_commands::l400_chgobjd,
        ),
        "DSPOBJAUT" => dispatch_spec(
            command,
            args,
            &["OBJ", "LIB", "OBJTYPE"],
            ffi_commands::l400_dspobjaut,
        ),
        "GRTOBJAUT" => dispatch_spec(
            command,
            args,
            &["OBJ", "LIB", "OBJTYPE", "USER", "AUT"],
            ffi_commands::l400_grtobjaut,
        ),
        "RVKOBJAUT" => dispatch_spec(
            command,
            args,
            &["OBJ", "LIB", "OBJTYPE", "USER"],
            ffi_commands::l400_rvkobjaut,
        ),
        "CHKOBJAUT" => dispatch_spec(
            command,
            args,
            &["OBJ", "LIB", "OBJTYPE", "USER", "AUT"],
            ffi_commands::l400_chkobjaut,
        ),
        "CHKOBJINT" => dispatch_spec(
            command,
            args,
            &["OBJ", "LIB", "OBJTYPE", "REPAIR"],
            ffi_commands::l400_chkobjint,
        ),
        "DSPPOLICY" => {
            ffi_commands::l400_dsppolicy();
            ExitCode::SUCCESS
        }
        "DSPAUD" => {
            ffi_commands::l400_dspaudit();
            ExitCode::SUCCESS
        }
        "CRTLIB" => dispatch_spec(
            command,
            args,
            &["LIB", "NAME", "TEXT", "CRTAUT"],
            ffi_commands::l400_crtlib,
        ),
        "WRKLIB" => dispatch_spec(command, args, &["LIB"], ffi_commands::l400_wrklib),
        "DSPLIB" => dispatch_spec(command, args, &["LIB"], ffi_commands::l400_dsplib),
        "DLTLIB" => dispatch_unary_required(
            command,
            args,
            &["LIB", "NAME"],
            "DLTLIB LIB(QGPL)",
            ffi_commands::l400_dltlib,
        ),
        "ADDLIBLE" => dispatch_unary_required(
            command,
            args,
            &["LIB"],
            "ADDLIBLE LIB(QGPL)",
            ffi_commands::l400_addlible,
        ),
        "RMVLIBLE" => dispatch_unary_required(
            command,
            args,
            &["LIB"],
            "RMVLIBLE LIB(QGPL)",
            ffi_commands::l400_rmvlible,
        ),
        "CHGLIBL" => dispatch_spec(
            command,
            args,
            &["LIB", "POSITION"],
            ffi_commands::l400_chglibl,
        ),
        "DSPLIBL" => {
            ffi_commands::l400_dsplibl();
            ExitCode::SUCCESS
        }
        "CHGCURLIB" => dispatch_unary_required(
            command,
            args,
            &["LIB", "CURLIB"],
            "CHGCURLIB LIB(QGPL)",
            ffi_commands::l400_chgcurlib,
        ),
        "RNMOBJ" => dispatch_rnmobj(args),
        "CRTPGM" => dispatch_unary_required(
            command,
            args,
            &["PGM", "NAME"],
            "CRTPGM PGM(MYPGM)",
            ffi_commands::l400_crtpgm,
        ),
        "CRTCLPGM" => dispatch_crtclpgm(args),
        "CALL" => dispatch_unary_required(
            command,
            args,
            &["PGM"],
            "CALL PGM(QGPL/MYPGM)",
            ffi_commands::l400_call,
        ),
        "GO" => dispatch_go(command, args),
        "SIGNOFF" => dispatch_signoff(),
        "STRPDM" => {
            ffi_commands::l400_strpdm();
            ExitCode::SUCCESS
        }
        "STRSEU" => dispatch_strseu(args),
        "STRSQL" => dispatch_strsql(args),
        "WRKMBRPDM" => dispatch_unary_required(
            command,
            args,
            &["FILE"],
            "WRKMBRPDM FILE(QGPL/QCLSRC)",
            ffi_commands::l400_wrkmbrpdm,
        ),
        "DLTMBR" => dispatch_spec(
            command,
            args,
            &["FILE", "MBR", "CONFIRM"],
            ffi_commands::l400_dltmbr,
        ),
        "CPYMBR" => dispatch_spec(
            command,
            args,
            &["FILE", "MBR", "TOMBR"],
            ffi_commands::l400_cpymbr,
        ),
        "CHGMBRD" => dispatch_spec(
            command,
            args,
            &["FILE", "MBR", "TEXT"],
            ffi_commands::l400_chgmbrd,
        ),
        "SBMJOB" => dispatch_sbmjob(args),
        "CRTPF" => dispatch_spec(
            command,
            args,
            &["FILE", "LIB", "RCDLEN", "FIELDS", "KEY", "TEXT"],
            ffi_commands::l400_crtpf,
        ),
        "CRTLF" => dispatch_spec(
            command,
            args,
            &["FILE", "LIB", "SRCFILE", "SRCLIB", "KEY", "TEXT"],
            ffi_commands::l400_crtlf,
        ),
        "DSPPFM" => dispatch_spec(
            command,
            args,
            &["FILE", "LIB", "MBR"],
            ffi_commands::l400_dsppfm,
        ),
        "CLRPFM" => dispatch_spec(
            command,
            args,
            &["FILE", "LIB", "MBR", "CONFIRM"],
            ffi_commands::l400_clrpfm,
        ),
        "ADDPFM" => dispatch_spec(
            command,
            args,
            &["FILE", "LIB", "MBR"],
            ffi_commands::l400_addpfm,
        ),
        "WRTPFM" => dispatch_spec(
            command,
            args,
            &["FILE", "LIB", "MBR", "KEY", "DATA"],
            ffi_commands::l400_wrtpfm,
        ),
        "CRTDTAQ" => dispatch_spec(command, args, &["DTAQ", "LIB"], ffi_commands::l400_crtdtaq),
        "SNDDTAQ" => dispatch_spec(
            command,
            args,
            &["DTAQ", "LIB", "MSG"],
            ffi_commands::l400_snddtaq_cmd,
        ),
        "RCVDTAQ" => dispatch_spec(
            command,
            args,
            &["DTAQ", "LIB", "WAIT"],
            ffi_commands::l400_rcvdtaq,
        ),
        "DSPDTAQ" => dispatch_spec(
            command,
            args,
            &["DTAQ", "OBJ", "LIB"],
            ffi_commands::l400_dspdtaq,
        ),
        _ => {
            eprintln!("ERROR: comando Linux/400 no reconocido: {command}");
            print_usage(Some(command));
            ExitCode::from(2)
        }
    }
}

fn dispatch_spec(
    command: &str,
    args: &[String],
    keys: &[&str],
    callback: extern "C" fn(*const c_char),
) -> ExitCode {
    if let Some(error) = validate_named_args(command, args, keys) {
        eprintln!("CPF0006 [l400cmd] {error}");
        return ExitCode::from(2);
    }
    let spec = command_spec(args, keys);
    call_with_cstring(&spec, callback)
}

fn validate_named_args(command: &str, args: &[String], keys: &[&str]) -> Option<String> {
    let metadata_keys = l400::command_metadata(command)
        .map(|metadata| metadata.parameter_names())
        .unwrap_or_default();
    for arg in args {
        let key = arg
            .split_once('(')
            .or_else(|| arg.split_once('='))
            .map(|(key, _)| key.trim().to_uppercase());
        let Some(key) = key else {
            continue;
        };
        let in_metadata = metadata_keys.iter().any(|allowed| *allowed == key);
        let in_dispatch_aliases = keys.iter().any(|allowed| *allowed == key);
        if !in_metadata && !in_dispatch_aliases {
            return Some(format!("parametro {} no valido", key));
        }
    }
    None
}

fn dispatch_sbmjob(args: &[String]) -> ExitCode {
    if extract_named_arg(args, &["JOBPTY"]).is_some() {
        eprintln!("CPF9898 JOBPTY requires the authenticated scheduler service");
        return ExitCode::from(1);
    }
    let cmd = extract_named_arg(args, &["CMD"]).or_else(|| {
        positional_args(args, &["CMD", "JOB", "JOBQ"])
            .first()
            .cloned()
    });
    let Some(cmd) = cmd else {
        eprintln!("ERROR: SBMJOB requiere CMD(...).");
        eprintln!("Uso: SBMJOB CMD(WRKSYSSTS) JOB(MYJOB) JOBQ(QBATCH)");
        return ExitCode::from(2);
    };
    let job = extract_named_arg(args, &["JOB"]).unwrap_or_else(|| "QBATCH".to_string());
    let jobq = extract_named_arg(args, &["JOBQ"]).unwrap_or_else(|| "QBATCH".to_string());
    match Command::new("sbmjob")
        .arg("--job")
        .arg(job)
        .arg("--jobq")
        .arg(jobq)
        .arg(cmd)
        .status()
    {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(error) => {
            eprintln!("ERROR: no se pudo ejecutar sbmjob: {error}");
            ExitCode::from(1)
        }
    }
}

fn dispatch_unary_required(
    command: &str,
    args: &[String],
    keys: &[&str],
    usage: &str,
    callback: extern "C" fn(*const c_char),
) -> ExitCode {
    if let Some(error) = validate_named_args(command, args, keys) {
        eprintln!("CPF0006 [l400cmd] {error}");
        return ExitCode::from(2);
    }
    let value =
        extract_named_arg(args, keys).or_else(|| positional_args(args, keys).first().cloned());
    match value {
        Some(value) => call_with_cstring(&value, callback),
        None => {
            eprintln!("ERROR: faltan parámetros para {command}.");
            eprintln!("Uso: {usage}");
            ExitCode::from(2)
        }
    }
}

fn dispatch_rnmobj(args: &[String]) -> ExitCode {
    let keys = ["OBJ", "NEWNAME"];
    let positional = positional_args(args, &keys);
    let current = extract_named_arg(args, &["OBJ"]).or_else(|| positional.first().cloned());
    let new_name = extract_named_arg(args, &["NEWNAME"]).or_else(|| positional.get(1).cloned());
    let (Some(current), Some(new_name)) = (current, new_name) else {
        eprintln!("ERROR: RNMOBJ requiere el nombre actual y el nuevo nombre.");
        eprintln!("Uso: RNMOBJ OBJ(OLDPGM) NEWNAME(NEWPGM)");
        return ExitCode::from(2);
    };

    call_with_two_cstrings(&current, &new_name, ffi_commands::l400_rnmobj)
}

fn dispatch_crtclpgm(args: &[String]) -> ExitCode {
    let keys = ["PGM", "SRCFILE", "SRCMBR"];
    let positional = positional_args(args, &keys);
    let pgm = extract_named_arg(args, &["PGM"]).or_else(|| positional.first().cloned());
    let srcfile = extract_named_arg(args, &["SRCFILE"])
        .or_else(|| positional.get(1).cloned())
        .unwrap_or_else(|| "QGPL/QCLSRC".to_string());
    let srcmbr = extract_named_arg(args, &["SRCMBR"])
        .or_else(|| positional.get(2).cloned())
        .unwrap_or_else(|| "MAIN.CLP".to_string());
    let Some(pgm) = pgm else {
        eprintln!("ERROR: CRTCLPGM requiere PGM.");
        eprintln!("Uso: CRTCLPGM PGM(QGPL/HELLO) SRCFILE(QGPL/QCLSRC) SRCMBR(HELLO.CLP)");
        return ExitCode::from(2);
    };

    call_with_three_cstrings(&pgm, &srcfile, &srcmbr, ffi_commands::l400_crtclpgm)
}

fn dispatch_strseu(args: &[String]) -> ExitCode {
    let keys = ["FILE", "MBR"];
    let positional = positional_args(args, &keys);
    let file = extract_named_arg(args, &["FILE"]).or_else(|| positional.first().cloned());
    let member = extract_named_arg(args, &["MBR"]).or_else(|| positional.get(1).cloned());
    let (Some(file), Some(member)) = (file, member) else {
        eprintln!("ERROR: STRSEU requiere FILE y MBR.");
        eprintln!("Uso: STRSEU FILE(QGPL/QCLSRC) MBR(HELLO.CLP)");
        return ExitCode::from(2);
    };

    call_with_two_cstrings(&file, &member, ffi_commands::l400_strseu)
}

fn dispatch_strsql(args: &[String]) -> ExitCode {
    if args.is_empty() {
        ffi_commands::l400_strsql();
        return ExitCode::SUCCESS;
    }

    let statement = args.join(" ");
    match l400::run_sql_statement(&statement, None) {
        Ok(l400::SqlStatementResult::Query(result)) => {
            print_query_result(result);
            ExitCode::SUCCESS
        }
        Ok(l400::SqlStatementResult::Message(message)) => {
            println!("SQL0000 {}", message);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("SQL9001 [STRSQL] {error}");
            ExitCode::from(1)
        }
    }
}

fn print_query_result(result: l400::QueryResult) {
    let page_size = env::var("L400_SQL_PAGE_SIZE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(20);
    let widths = result
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            result
                .rows
                .iter()
                .filter_map(|row| row.get(index))
                .map(String::len)
                .max()
                .unwrap_or(0)
                .max(column.len())
                .min(32)
        })
        .collect::<Vec<_>>();
    print_row(&result.columns, &widths);
    if result.rows.is_empty() {
        println!("(sin filas)");
        return;
    }
    for (index, row) in result.rows.iter().enumerate() {
        if index > 0 && index % page_size == 0 {
            println!("-- mas -- fila {}", index + 1);
            print_row(&result.columns, &widths);
        }
        print_row(row, &widths);
    }
}

fn print_row(row: &[String], widths: &[usize]) {
    let cells = row
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let width = widths.get(index).copied().unwrap_or(16);
            let mut value = value.clone();
            if value.len() > width {
                value.truncate(width);
            }
            format!("{value:width$}")
        })
        .collect::<Vec<_>>();
    println!("{}", cells.join(" | "));
}

fn dispatch_go(command: &str, args: &[String]) -> ExitCode {
    let target = extract_named_arg(args, &["MENU"])
        .or_else(|| positional_args(args, &["MENU"]).first().cloned());
    let Some(target) = target else {
        eprintln!("ERROR: faltan parámetros para {command}.");
        eprintln!("Uso: GO MAIN");
        return ExitCode::from(2);
    };

    if target.trim().eq_ignore_ascii_case("MAIN") {
        return launch_main_menu();
    }

    call_with_cstring(&target, ffi_commands::l400_go)
}

fn launch_main_menu() -> ExitCode {
    if !stdin().is_terminal() || !stdout().is_terminal() {
        return call_with_cstring("MAIN", ffi_commands::l400_go);
    }

    match Command::new("os400-tui").status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(error) => {
            eprintln!("ERROR: no se pudo lanzar os400-tui: {error}");
            ExitCode::from(1)
        }
    }
}

fn dispatch_signoff() -> ExitCode {
    if stdin().is_terminal() && stdout().is_terminal() {
        let parent_pid = unsafe { libc::getppid() };
        if parent_pid > 1 {
            let parent_name = std::fs::read_to_string(format!("/proc/{parent_pid}/comm"))
                .ok()
                .map(|value| value.trim().to_string())
                .unwrap_or_default();
            if matches!(
                parent_name.as_str(),
                "sh" | "ash" | "bash" | "dash" | "busybox"
            ) {
                println!("[SIGNOFF] Cerrando sesión Linux/400.");
                let result = unsafe { libc::kill(parent_pid, libc::SIGHUP) };
                if result == 0 {
                    return ExitCode::SUCCESS;
                }
            }
        }
    }

    ffi_commands::l400_signoff();
    ExitCode::SUCCESS
}

fn call_with_cstring(value: &str, callback: extern "C" fn(*const c_char)) -> ExitCode {
    match CString::new(value) {
        Ok(value) => {
            callback(value.as_ptr());
            ExitCode::SUCCESS
        }
        Err(_) => {
            eprintln!("ERROR: los parámetros no pueden contener bytes NUL.");
            ExitCode::from(2)
        }
    }
}

fn call_with_two_cstrings(
    first: &str,
    second: &str,
    callback: extern "C" fn(*const c_char, *const c_char),
) -> ExitCode {
    let first = match CString::new(first) {
        Ok(value) => value,
        Err(_) => {
            eprintln!("ERROR: los parámetros no pueden contener bytes NUL.");
            return ExitCode::from(2);
        }
    };
    let second = match CString::new(second) {
        Ok(value) => value,
        Err(_) => {
            eprintln!("ERROR: los parámetros no pueden contener bytes NUL.");
            return ExitCode::from(2);
        }
    };

    callback(first.as_ptr(), second.as_ptr());
    ExitCode::SUCCESS
}

fn call_with_three_cstrings(
    first: &str,
    second: &str,
    third: &str,
    callback: extern "C" fn(*const c_char, *const c_char, *const c_char),
) -> ExitCode {
    let first = match CString::new(first) {
        Ok(value) => value,
        Err(_) => {
            eprintln!("ERROR: los parámetros no pueden contener bytes NUL.");
            return ExitCode::from(2);
        }
    };
    let second = match CString::new(second) {
        Ok(value) => value,
        Err(_) => {
            eprintln!("ERROR: los parámetros no pueden contener bytes NUL.");
            return ExitCode::from(2);
        }
    };
    let third = match CString::new(third) {
        Ok(value) => value,
        Err(_) => {
            eprintln!("ERROR: los parámetros no pueden contener bytes NUL.");
            return ExitCode::from(2);
        }
    };

    callback(first.as_ptr(), second.as_ptr(), third.as_ptr());
    ExitCode::SUCCESS
}

fn extract_named_arg(args: &[String], keys: &[&str]) -> Option<String> {
    for (index, arg) in args.iter().enumerate() {
        let trimmed = arg.trim();
        for key in keys {
            if let Some(value) = parse_named_arg(trimmed, key) {
                return Some(value);
            }
            if trimmed.eq_ignore_ascii_case(key) {
                return args.get(index + 1).cloned();
            }
        }
    }
    None
}

fn command_spec(args: &[String], keys: &[&str]) -> String {
    let mut parts = Vec::new();
    for key in keys {
        if let Some(value) = extract_named_arg(args, &[*key]) {
            let normalized_key = if *key == "FILTER" { "OBJ" } else { key };
            parts.push(l400::cl::encode_field(
                normalized_key,
                &l400::cl::decode_value(&value),
            ));
        }
    }

    let positionals = positional_args(args, keys);
    if let (Some(first_key), Some(first_positional)) = (keys.first(), positionals.first()) {
        let normalized_key = normalize_spec_key(first_key);
        if !parts
            .iter()
            .any(|part| part.starts_with(&format!("{normalized_key}=")))
        {
            parts.push(l400::cl::encode_field(
                &normalized_key,
                &l400::cl::decode_value(first_positional),
            ));
        }
    }

    parts.join(" ")
}

fn normalize_spec_key(key: &str) -> String {
    if key == "FILTER" {
        "OBJ".to_string()
    } else {
        key.to_uppercase()
    }
}

fn parse_named_arg(token: &str, key: &str) -> Option<String> {
    let (candidate, value) = l400::cl::named_argument(token).ok()??;
    candidate.eq_ignore_ascii_case(key).then_some(value)
}

fn positional_args(args: &[String], keys: &[&str]) -> Vec<String> {
    let mut positionals = Vec::new();
    let mut skip_next = false;

    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }

        if keys.iter().any(|key| arg.eq_ignore_ascii_case(key)) {
            skip_next = true;
            continue;
        }

        if keys.iter().any(|key| parse_named_arg(arg, key).is_some()) {
            continue;
        }

        positionals.push(arg.clone());
    }

    positionals
}

fn print_usage(bad_command: Option<&str>) {
    if let Some(command) = bad_command {
        eprintln!("Comando no soportado: {command}");
    }
    eprintln!("Uso:");
    eprintln!("  l400cmd <CMD> [parámetros]");
    eprintln!("  <CMD> [parámetros]");
    eprintln!("Comandos disponibles:");
    for command in COMMAND_BINARIES {
        eprintln!("  {command}");
    }
    eprintln!("Notas:");
    eprintln!("  - Acepta FILE(QGPL/QCLSRC), FILE=QGPL/QCLSRC o argumentos posicionales.");
    eprintln!("  - STRSQL acepta stdin o una sentencia SQL entre comillas.");
}

#[cfg(test)]
mod tests {
    #[test]
    fn subsystem_save_and_scheduler_commands_need_the_runtime() {
        for command in [
            "WRKSBS",
            "DSPSBS",
            "WRKSAVF",
            "SAVLIB",
            "SAVOBJ",
            "DSPSAVF",
            "RSTOBJ",
            "RSTLIB",
            "L400DSPCUR",
            "L400CTLCUR",
        ] {
            assert!(super::COMMAND_BINARIES.contains(&command));
            assert_eq!(
                super::dispatch(command, &[]),
                std::process::ExitCode::from(1)
            );
        }
    }
    #[test]
    fn pending_priority_cli_is_listed_and_requires_the_runtime() {
        assert!(super::COMMAND_BINARIES.contains(&"CHGJOB"));
        assert_eq!(
            super::dispatch("CHGJOB", &["JOB(1)".into(), "JOBPTY(10)".into()]),
            std::process::ExitCode::from(1)
        );
    }
    use super::{
        COMMAND_BINARIES, command_spec, parse_named_arg, positional_args, validate_named_args,
    };

    #[test]
    fn history_cli_output_exposes_discoverable_id_and_selected_event_code() {
        let mut response = l400::service::Response {
            version: l400::service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "Own historical observations".into(),
            session: None,
            tables: vec![l400::service::ResultTable {
                columns: ["SESSION", "CLASS", "MATCHES"].map(String::from).into(),
                rows: vec![vec![
                    Some("a".repeat(32)),
                    Some("*ERROR".into()),
                    Some("1".into()),
                ]],
            }],
        };
        let output = super::runtime_output("L400DSPSESSIONLOG", &response);
        assert!(output.starts_with("CPF0000 Own historical observations\n"));
        assert!(output.contains(&format!("{}\t*ERROR\t1", "a".repeat(32))));
        response.tables = vec![l400::service::ResultTable {
            columns: ["SEQUENCE", "CODE", "CLASS"].map(String::from).into(),
            rows: vec![vec![
                Some("2".into()),
                Some("CPF2204".into()),
                Some("*ERROR".into()),
            ]],
        }];
        assert!(
            super::runtime_output("l400dspsessionlog", &response).contains("2\tCPF2204\t*ERROR")
        );
    }
    #[test]
    fn history_cli_output_omits_error_rows_and_preserves_other_command_output() {
        let mut response = l400::service::Response {
            version: l400::service::PROTOCOL_VERSION,
            code: "CPF2204".into(),
            message: "Access denied".into(),
            session: None,
            tables: vec![l400::service::ResultTable {
                columns: vec!["SESSION".into()],
                rows: vec![vec![Some("old-row-must-not-appear".into())]],
            }],
        };
        assert_eq!(
            super::runtime_output("L400DSPSESSIONLOG", &response),
            "CPF2204 Access denied"
        );
        response.code = "CPF0000".into();
        response.message = "Runtime configuration".into();
        assert_eq!(
            super::runtime_output("WRKSYSSTS", &response),
            "CPF0000 Runtime configuration"
        );
    }
    #[test]
    fn parse_named_arg_supports_parentheses() {
        assert_eq!(
            parse_named_arg("FILE(QGPL/QCLSRC)", "FILE"),
            Some("QGPL/QCLSRC".to_string())
        );
    }

    #[test]
    fn parse_named_arg_supports_equals() {
        assert_eq!(
            parse_named_arg("MBR=HELLO.CLP", "MBR"),
            Some("HELLO.CLP".to_string())
        );
    }

    #[test]
    fn positional_args_skip_named_assignments() {
        let args = vec![
            "FILE(QGPL/QCLSRC)".to_string(),
            "MBR".to_string(),
            "HELLO.CLP".to_string(),
            "EXTRA".to_string(),
        ];

        assert_eq!(positional_args(&args, &["FILE", "MBR"]), vec!["EXTRA"]);
    }

    #[test]
    fn command_spec_keeps_wrkobj_filters() {
        let args = vec![
            "OBJ(QSYS/WRK*)".to_string(),
            "OBJTYPE(*CMD)".to_string(),
            "LIB(QSYS)".to_string(),
        ];

        assert_eq!(
            command_spec(&args, &["OBJ", "OBJTYPE", "LIB"]),
            "OBJ='QSYS/WRK*' OBJTYPE='*CMD' LIB='QSYS'"
        );
    }

    #[test]
    fn command_spec_maps_positional_object() {
        let args = vec!["QGPL/DEMO".to_string(), "CONFIRM(*YES)".to_string()];

        assert_eq!(
            command_spec(&args, &["OBJ", "CONFIRM"]),
            "CONFIRM='*YES' OBJ='QGPL/DEMO'"
        );
    }

    #[test]
    fn command_spec_maps_positional_to_first_command_key() {
        let args = vec!["QPGMR".to_string()];

        assert_eq!(command_spec(&args, &["USRPRF", "ACTION"]), "USRPRF='QPGMR'");
    }

    #[test]
    fn command_spec_does_not_overwrite_named_first_key() {
        let args = vec!["USRPRF(QPGMR)".to_string(), "EXTRA".to_string()];

        assert_eq!(command_spec(&args, &["USRPRF", "ACTION"]), "USRPRF='QPGMR'");
    }

    #[test]
    fn command_binaries_are_backed_by_metadata() {
        for command in COMMAND_BINARIES {
            assert!(
                l400::command_metadata(command).is_some(),
                "missing metadata for {command}"
            );
        }
    }

    #[test]
    fn validation_uses_command_metadata() {
        let args = vec!["BOGUS(1)".to_string()];

        assert_eq!(
            validate_named_args("WRKOBJ", &args, &["OBJ", "FILTER", "OBJTYPE", "LIB"]),
            Some("parametro BOGUS no valido".to_string())
        );
    }
}

#[cfg(test)]
mod journal_cli_tests {
    use super::*;
    fn fixture() -> l400::service::Response {
        serde_json::from_str(include_str!(
            "../../tests/fixtures/journal-committed-page.json"
        ))
        .unwrap()
    }
    #[test]
    fn checked_journal_cli_exposes_complete_metadata_and_snapshot_limits() {
        let r = fixture();
        let text = checked_runtime_output("l400dspjrn", &r).unwrap();
        for value in [
            "CPF0000",
            "NEXT_FROMSEQ 21",
            "SQL_ACTOR_ROLE: old_sql_role_not_a_person",
            "NOT a commit watermark",
            "not Unix identity",
            "CURRENT_LIBRARY: LIB",
        ] {
            assert!(text.contains(value), "{value}");
        }
        assert!(!text.contains(&r.message));
    }
    #[test]
    fn malformed_success_is_an_error_and_failed_responses_never_display_rows() {
        let mut r = fixture();
        r.tables[1].rows[0][4] = Some("30".into());
        assert!(checked_runtime_output("L400DSPJRN", &r).is_err());
        r.code = "CPF2204".into();
        r.message = "Denied".into();
        let text = checked_runtime_output("L400DSPJRN", &r).unwrap();
        assert_eq!(text, "CPF2204 Denied");
        assert!(!text.contains("SQL_ACTOR_ROLE"));
        r.code = "CPF0000".into();
        r.message = "Configuration".into();
        assert_eq!(
            checked_runtime_output("WRKSYSSTS", &r).unwrap(),
            runtime_output("WRKSYSSTS", &r)
        );
    }
}
