//! Non-SQL catalog and job operations on the original, parked PostgreSQL job.
//! Never admit a resource delivery, a second connection or a mutation in an
//! open/failed transaction. The ordinary dispatcher still owns authorization,
//! target resolution, catalog serialization, journal and command validation.
use super::{Response, Session, invalid, own_services};
use std::io;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Access {
    Inspect,
    Publish,
    SystemValue,
    Operator,
    Recovery,
    Catalog,
    Authority,
    Queue,
    Batch,
}

pub(super) fn classify(command: &str, args: &[String], source_addpfm: bool) -> Option<Access> {
    use Access::*;
    Some(match command {
        "WRKOBJ" | "DSPOBJD" | "WRKLIB" | "STRPDM" | "STRSEU" | "DSPLIB" | "DSPLOG"
        | "CHKOBJINT" | "WRKMBRPDM" | "DSPCMD" | "WRKCMD" | "WRKACTJOB" | "WRKJOB"
        | "WRKUSRJOB" | "WRKJOBQ" | "L400WRKSBS" | "L400DSPSBS" | "WRKSBS" | "DSPSBS"
        | "WRKPOOL" | "DSPJOBLOG" | "WRKSYSVAL" | "WRKSYSSTS" | "DSPPOLICY" | "DSPAUD" | "GO"
        | "DSPMNU" => Inspect,
        // These commands use the caller's original catalog handle or the
        // filesystem. None of them can use the parked SQL facade for data.
        "GRTOBJAUT" | "RVKOBJAUT" | "DSPOBJAUT" | "CHKOBJAUT" => Authority,
        name if super::catalog::autl::handles(name) => Authority,
        "CRTLIB" | "DLTLIB" | "CRTCMD" | "CRTMNU" | "CHGOBJD" | "RNMOBJ" | "DLTOBJ" | "CPYOBJ"
        | "CRTDTAQ" | "SNDDTAQ" | "RCVDTAQ" | "DSPDTAQ" => Catalog,
        // These observers deliberately use a committed read-only snapshot.
        // Do not end the original job's transaction to inspect the journal.
        "L400DSPJRN" => Inspect,
        "L400JRNRCV" => {
            let fields = crate::cl::parse_fields(&args.join(" ")).ok()?;
            match fields.get("OP")?.as_str() {
                "LIST" | "HISTORY" | "POINTS" => Inspect,
                "CREATE" | "DELETE" | "RECOVER" => Catalog,
                _ => return None,
            }
        }
        // Read the authenticated, committed xattr without touching SQL.
        // Creation and changes remain outside an open unit of work.
        "DSPDTAARA" | "RTVDTAARA" => Inspect,
        "CRTDTAARA" | "CHGDTAARA" => Catalog,
        "L400SRC" => {
            let fields = crate::cl::parse_fields(&args.join(" ")).ok()?;
            match fields.get("OP")?.as_str() {
                "READ" => Inspect,
                "WRITE" => Publish,
                _ => return None,
            }
        }
        // The PF overload goes through the existing SQL data facade.
        "ADDPFM" if source_addpfm => Publish,
        // Queue creation and dispatch controls use the catalog and
        // scheduler stores. They never access the parked connection.
        "WRKOUTQ" => Inspect,
        "CRTOUTQ" | "HLDOUTQ" | "RLSOUTQ" | "HLDJOBQ" | "RLSJOBQ" | "CHGJOBQ" => Queue,
        // A submitted program runs in a distinct scheduler-owned job.
        // Keep its admission and controls out of the caller's transaction.
        "SBMJOB" | "CHGJOB" | "HLDJOB" | "RLSJOB" | "ENDJOB" | "L400CHGBUD" => Batch,
        // CLS/JOBD definitions use the committed filesystem catalog and
        // scheduler history. They cannot borrow the caller's SQL transaction.
        "L400DSPCLS" | "L400DSPJOBD" | "L400DSPDEF" | "L400DSPBUD" => Inspect,
        "L400CRTCLS" | "L400CRTJOBD" | "L400REVCLS" | "L400REVJOBD" | "L400DLTCLS"
        | "L400DLTJOBD" => Catalog,
        "CHGSYSVAL" => SystemValue,
        name if super::data_area::backup::commands::handles(name) => Recovery,
        "L400OPS" if super::operations::inspect(args) => Inspect,
        "WRKUSRPRF" if super::operations::profiles::inspect(args) => Inspect,
        "DSPUSRPRF" => Inspect,
        // The installed console uses this review immediately before the
        // local power action. A completed query may leave SQL parked, but
        // an open or failed transaction must never authorize shutdown.
        "PWRDWNSYS" | "L400OPS" | "WRKUSRPRF" | "CRTUSRPRF" | "CHGUSRPRF" | "DLTUSRPRF" => Operator,
        "CRTSRCPF" | "CPYMBR" | "CPYSRCF" | "CHGMBRD" | "CHGPFM" | "DLTMBR" | "RMVM" | "CRTPGM"
        | "CRTCMOD" | "CRTCLMOD" | "CRTCBLMOD" | "CRTCLPGM" | "CRTCBLPGM" | "CRTRPGPGM" => Publish,
        _ => return None,
    })
}

impl Access {
    pub(super) fn admit(
        self,
        session: &mut Session,
        resources: &mut own_services::Job,
    ) -> io::Result<()> {
        resources.check_parked_job(session)?;
        if self != Self::Inspect
            && !matches!(
                resources.with_sql(session, |s| Ok(s.is_usable()
                    && s.transaction_state() == l400_sql_session::TransactionState::Idle)),
                Ok(true)
            )
        {
            let message = if self == Self::Operator {
                "Operator changes require an idle SQL job. Review COMMIT or ROLLBACK first."
            } else if matches!(self, Self::Authority | Self::Catalog) {
                "Catalog and authority requests require an idle SQL job. Review COMMIT or ROLLBACK first."
            } else if self == Self::Batch {
                "Batch submission, budgets and control require an idle SQL job. Review COMMIT or ROLLBACK first."
            } else if self == Self::Queue {
                "Queue changes require an idle SQL job. Review COMMIT or ROLLBACK first."
            } else if self == Self::Recovery {
                "Selective backup requires an idle SQL job. Review COMMIT or ROLLBACK first."
            } else if self == Self::SystemValue {
                "Changing system values requires an idle SQL job. Review COMMIT or ROLLBACK first."
            } else {
                "Source publication requires an idle SQL job. Review COMMIT or ROLLBACK first."
            };
            return Err(invalid(message));
        }
        Ok(())
    }

    pub(super) fn after_failure(self, error: io::Error) -> Response {
        match self {
            Self::Inspect => Response::status("CPF0001", error),
            Self::Operator => Response::status(
                "CPF9898",
                "Job validation failed. Review L400OPS before retrying the operation.",
            ),
            Self::Authority | Self::Catalog => Response::status(
                "CPF9898",
                "Job validation failed. Check object and authority changes before retrying.",
            ),
            Self::Batch => Response::status(
                "CPF9898",
                "Job validation failed. Inspect WRKUSRJOB and DSPJOBLOG before retrying.",
            ),
            Self::Queue => Response::status(
                "CPF9898",
                "Job validation failed. Review the queue and dispatch state before retrying.",
            ),
            Self::Recovery => Response::status(
                "CPF9898",
                "Job validation failed. Inspect the save and object before retrying.",
            ),
            Self::SystemValue => Response::status(
                "CPF9898",
                "Job validation failed. Review WRKSYSVAL before retrying the change.",
            ),
            Self::Publish => Response::status(
                "CPF9898",
                format!(
                    "Job validation failed after source request. Check catalog effects before retrying. {error}"
                ),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Access::*, classify};

    #[test]
    fn classify_exact_operations_not_general_catalog_or_job_mutation() {
        for name in ["WRKMBRPDM", "WRKJOB", "DSPJOBLOG", "DSPCMD"] {
            assert_eq!(classify(name, &[], false), Some(Inspect));
        }
        for mode in ["*CNTRLD", "*RESTART"] {
            let args = [format!("OPTION({mode})"), "CONFIRM(*YES)".to_owned()];
            assert_eq!(classify("PWRDWNSYS", &args, false), Some(Operator));
        }
        for name in ["CRTSRCPF", "CRTRPGPGM", "CRTCLPGM", "CHGMBRD"] {
            assert_eq!(classify(name, &[], false), Some(Publish));
        }
        for name in ["GRTOBJAUT", "DSPOBJAUT", "CRTAUTL", "CHGAUTLE", "DSPAUTL"] {
            assert_eq!(classify(name, &[], false), Some(Authority));
        }
        assert_eq!(classify("L400DSPJRN", &[], false), Some(Inspect));
        for (arg, expected) in [
            ("OP(LIST)", Some(Inspect)),
            ("OP(HISTORY)", Some(Inspect)),
            ("OP(POINTS)", Some(Inspect)),
            ("OP(CREATE)", Some(Catalog)),
            ("OP(RECOVER)", Some(Catalog)),
            ("OP(DELETE)", Some(Catalog)),
            ("OP(LIST) OP(DELETE)", None),
            ("OP(CREATE) RCV('OP(LIST)')", Some(Catalog)),
            ("RCV('OP(HISTORY)')", None),
        ] {
            assert_eq!(classify("L400JRNRCV", &[arg.into()], false), expected);
        }
        for name in ["DSPDTAARA", "RTVDTAARA"] {
            assert_eq!(classify(name, &[], false), Some(Inspect));
        }
        for name in ["DLTOBJ", "CRTDTAQ", "CRTDTAARA", "CHGDTAARA"] {
            assert_eq!(classify(name, &[], false), Some(Catalog));
        }
        assert_eq!(classify("WRKOUTQ", &[], false), Some(Inspect));
        for name in [
            "CRTOUTQ", "HLDOUTQ", "RLSOUTQ", "HLDJOBQ", "RLSJOBQ", "CHGJOBQ",
        ] {
            assert_eq!(classify(name, &[], false), Some(Queue));
        }
        for name in ["L400DSPCLS", "L400DSPJOBD", "L400DSPDEF", "L400DSPBUD"] {
            assert_eq!(classify(name, &[], false), Some(Inspect));
        }
        for name in [
            "L400CRTCLS",
            "L400CRTJOBD",
            "L400REVCLS",
            "L400REVJOBD",
            "L400DLTCLS",
            "L400DLTJOBD",
        ] {
            assert_eq!(classify(name, &[], false), Some(Catalog));
        }
        for name in [
            "SBMJOB",
            "CHGJOB",
            "HLDJOB",
            "RLSJOB",
            "ENDJOB",
            "L400CHGBUD",
        ] {
            assert_eq!(classify(name, &[], false), Some(Batch));
        }
        for name in [
            "RCVJOB",
            "L400RCVLEG",
            "L400CRTRTG",
            "L400DLTRTG",
            "L400CRTSBSD",
            "L400ADDJOBQE",
            "STRSBS",
            "ENDSBS",
            "CRTPF",
            "ADDPFM",
            "L400SRC",
            "DLTOUTQ",
            "L400RNMOUTQ",
            "STRPRTWTR",
        ] {
            assert_eq!(classify(name, &[], false), None);
        }
        assert_eq!(classify("ADDPFM", &[], true), Some(Publish));
        for (arg, access) in [
            ("OP(READ)", Some(Inspect)),
            ("OP(WRITE) CONTENT('OP(READ)')", Some(Publish)),
            ("OP(READ) OP(WRITE)", None),
            ("OP(OTHER)", None),
        ] {
            assert_eq!(classify("L400SRC", &[arg.into()], false), access);
        }
    }
}
