use super::{CobolSqlProgram, JobDriver, Transport};
pub use l400_sql_session::cobol::Context;
use l400_sql_session::{
    Session,
    cobol::{self, Report},
};
pub type Entry = unsafe extern "C" fn(*mut *const Context) -> i32;
/// Borrow precisely one authenticated transport/session; caller owns libcob init.
/// No commit, rollback, cursor close, reconnect or execution on Drop.
pub fn run_with_transport<T: Transport>(
    source: &str,
    prefix: &str,
    transport: T,
    call: impl FnOnce(*const Context) -> i32,
) -> Result<Report<i32>, String> {
    let program = CobolSqlProgram::precompile(source, prefix).map_err(|e| e.to_string())?;
    program.c_entry_symbol().map_err(|e| e.to_string())?;
    let mut session = Session::new(JobDriver::new(transport).map_err(|e| e.to_string())?);
    let mut report = cobol::with_cobol(&program, &mut session, |context| call(context.as_ptr()));
    if !session.is_usable() {
        report.local_errors.push(
            "SQL job context unavailable on return; no reconnect/replay was performed".into(),
        );
    }
    Ok(report)
}
/// Known handled SQL errors may return normally; uncertain outcomes never become success.
pub(super) fn program_result(report: Report<i32>) -> Result<i32, String> {
    if !report.local_errors.is_empty() {
        return Err(report.local_errors.join("; "));
    }
    if report
        .steps
        .iter()
        .any(|s| matches!(&s.result,Err(e) if e.effect==l400_sql_session::Effect::Unknown))
    {
        return Err(
            "COBOL SQL operation outcome is unknown; no reconnect or replay was performed".into(),
        );
    }
    if !report.open_cursors.is_empty() {
        return Err(
            "COBOL SQL returned with open cursors; no implicit CLOSE/COMMIT/ROLLBACK was performed"
                .into(),
        );
    }
    Ok(report.returned)
}
/// Native COBSQL2 entry used by the generated main. Requires inherited job context.
/// # Safety
/// Source/prefix spans are readable UTF8 for their lengths. `entry` is the matching
/// GnuCOBOL function; it follows borrowed ABI1, same thread and retains no pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_cobsql_run_v1(
    source: *const u8,
    source_len: usize,
    prefix: *const u8,
    prefix_len: usize,
    entry: Option<Entry>,
) -> i32 {
    let result = (|| {
        if source.is_null() || prefix.is_null() || source_len > 65536 || prefix_len > 14 {
            return Err("Invalid COBSQL2 entry source/prefix span".into());
        }
        let source = unsafe { std::slice::from_raw_parts(source, source_len) };
        let prefix = unsafe { std::slice::from_raw_parts(prefix, prefix_len) };
        let source = std::str::from_utf8(source).map_err(|e| e.to_string())?;
        let prefix = std::str::from_utf8(prefix).map_err(|e| e.to_string())?;
        let entry = entry.ok_or("Missing COBSQL2 native entry")?;
        let transport = super::InheritedJob::configured().map_err(|e| e.to_string())?;
        let report = run_with_transport(source, prefix, transport, |context| {
            let mut borrowed = context;
            unsafe { entry(&mut borrowed) }
        })?;
        program_result(report)
    })();
    match result {
        Ok(n) => n,
        Err(e) => {
            crate::ffi::set_last_cpf("CPF0001");
            eprintln!("COBOL SQL: {e}");
            1
        }
    }
}
