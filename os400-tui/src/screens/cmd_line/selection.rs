//! Menu and command entry must send identical selectors on every refresh.
use super::{ScreenId, ScreenResult, SessionContext, normalize_file_spec};
use l400::cl::{self, DisplayMember, MemberSelection};

pub(in crate::screens) fn selection_route(
    command: &str,
    tokens: &[String],
    session: &SessionContext,
) -> Result<Option<ScreenResult>, String> {
    let Some((action, args)) = tokens.split_first() else {
        return Ok(None);
    };
    let route = match action.to_ascii_uppercase().as_str() {
        verb @ ("WRKACTJOB" | "WRKJOB" | "DSPJOBLOG") if session.uses_runtime() => {
            if l400::service::InteractiveQuery::parse(verb, args)
                .map_err(|e| format!("CPF0006 {e}"))?
                .is_none()
            {
                return Ok(None);
            }
            ScreenResult::with_data(ScreenId::InteractiveJobs, command)
        }
        "WRKLIB" => {
            let lib = cl::library_selector(args).map_err(|e| e.to_string())?;
            if lib == "*ALL" {
                ScreenResult::goto(ScreenId::WrkLib)
            } else {
                ScreenResult::with_data(ScreenId::WrkLib, lib)
            }
        }
        "WRKMBRPDM" | "DSPPFM" if args.is_empty() => {
            ScreenResult::with_data(ScreenId::CommandPrompt, command)
        }
        "WRKMBRPDM" => {
            let query = MemberSelection::parse(args).map_err(|e| e.to_string())?;
            let mut spec = normalize_file_spec(&query.file, session);
            if query.pattern != "*ALL" {
                spec.push('/');
                spec.push_str(&query.pattern);
            }
            ScreenResult::with_data(ScreenId::WrkMbrPdm, spec)
        }
        "DSPPFM" => {
            let query = DisplayMember::parse(args).map_err(|e| e.to_string())?;
            if query.update && !session.uses_runtime() {
                return Err("CPF0006 LOCK(*UPDATE) requires a database job.".into());
            }
            ScreenResult::with_data(ScreenId::DspPfm, command)
        }
        "WRKSYSVAL" if args.is_empty() => ScreenResult::goto(ScreenId::WrkSysVal),
        "WRKSYSVAL" => return Err("CPF0006 WRKSYSVAL accepts no parameters.".into()),
        _ => return Ok(None),
    };
    Ok(Some(route))
}
