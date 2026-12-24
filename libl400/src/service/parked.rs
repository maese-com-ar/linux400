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
}

pub(super) fn classify(command: &str, args: &[String], source_addpfm: bool) -> Option<Access> {
    use Access::*;
    Some(match command {
        "WRKOBJ" | "DSPOBJD" | "WRKLIB" | "CHKOBJINT" | "WRKMBRPDM" | "DSPCMD" | "WRKCMD"
        | "WRKACTJOB" | "WRKJOB" | "WRKUSRJOB" | "WRKJOBQ" | "L400WRKSBS" | "L400DSPSBS"
        | "WRKPOOL" | "DSPJOBLOG" | "WRKSYSVAL" | "WRKSYSSTS" | "DSPPOLICY" | "DSPAUD" => Inspect,
        // These commands use the caller's original catalog handle or the
        // filesystem. None of them can use the parked SQL facade for data.
        "GRTOBJAUT" | "RVKOBJAUT" | "DSPOBJAUT" | "CHKOBJAUT" => Authority,
        name if super::catalog::autl::handles(name) => Authority,
        "CRTLIB" | "CHGOBJD" | "RNMOBJ" | "DLTOBJ" | "CPYOBJ" | "CRTDTAQ" | "SNDDTAQ"
        | "RCVDTAQ" | "DSPDTAQ" | "L400DSPJRN" | "L400JRNRCV" => Catalog,
        name if super::data_area::handles(name) => Catalog,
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
        "CHGSYSVAL" => SystemValue,
        name if super::data_area::backup::commands::handles(name) => Recovery,
        "L400OPS" if super::operations::inspect(args) => Inspect,
        "WRKUSRPRF" if super::operations::profiles::inspect(args) => Inspect,
        "DSPUSRPRF" => Inspect,
        "L400OPS" | "WRKUSRPRF" | "CRTUSRPRF" | "CHGUSRPRF" | "DLTUSRPRF" => Operator,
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
        for name in ["CRTSRCPF", "CRTRPGPGM", "CRTCLPGM", "CHGMBRD"] {
            assert_eq!(classify(name, &[], false), Some(Publish));
        }
        for name in ["GRTOBJAUT", "DSPOBJAUT", "CRTAUTL", "CHGAUTLE", "DSPAUTL"] {
            assert_eq!(classify(name, &[], false), Some(Authority));
        }
        for name in ["DLTOBJ", "CRTDTAQ", "CHGDTAARA", "L400JRNRCV"] {
            assert_eq!(classify(name, &[], false), Some(Catalog));
        }
        for name in ["SBMJOB", "CHGJOB", "ENDJOB", "CRTPF", "ADDPFM", "L400SRC"] {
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
