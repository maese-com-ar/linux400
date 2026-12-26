use std::cell::Cell;
use std::ffi::CStr;
use std::os::raw::c_char;

thread_local! {
    static LAST_CPF_CODE: Cell<u32> = const { Cell::new(0) };
    static LAST_CPF_ID: Cell<Option<[u8; 7]>> = const { Cell::new(None) };
}

pub fn set_last_cpf(code: &str) {
    let normalized = crate::status::normalize_cpf(code);
    let normalized = if crate::status::is_cpf_identifier(&normalized) {
        normalized.as_str()
    } else {
        "CPF0001"
    };
    let numeric = normalized[3..].parse::<u32>().unwrap_or(1);
    let mut id = [0; 7];
    id.copy_from_slice(normalized.as_bytes());
    LAST_CPF_ID.set(Some(id));
    LAST_CPF_CODE.set(numeric);
}

pub fn clear_last_cpf() {
    LAST_CPF_ID.set(None);
    LAST_CPF_CODE.set(0);
}

pub fn status_matches_cpf(filter: &str) -> bool {
    let filter = filter.trim().to_ascii_uppercase();
    if !crate::status::is_cpf_identifier(&filter) || LAST_CPF_CODE.get() == 0 {
        return false;
    }
    if filter == "CPF0000" {
        return true;
    }
    LAST_CPF_ID
        .get()
        .is_some_and(|id| id.as_slice() == filter.as_bytes())
}

/// Match the current thread's exact CPF ID, or the existing CPF0000 generic monitor.
/// Numeric status remains compatible; malformed/non-CPF filters never match.
/// # Safety
/// `filter` must be null or a valid NUL-terminated C string for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_status_matches_cpf(filter: *const c_char) -> bool {
    if filter.is_null() {
        return false;
    }
    unsafe { CStr::from_ptr(filter) }
        .to_str()
        .is_ok_and(status_matches_cpf)
}

/// Write a UTF-8 program message to standard output with the SNDPGMMSG prefix.
///
/// # Safety
/// `msg` must be null or point to a valid NUL-terminated C string for the entire call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_sndpgmmsg(msg: *const c_char) {
    if msg.is_null() {
        return;
    }
    let c_str = unsafe { CStr::from_ptr(msg) };
    if let Ok(s) = c_str.to_str() {
        println!("[L400 SNDPGMMSG] {}", s);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_last_cpf_code() -> u32 {
    LAST_CPF_CODE.get()
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_clear_status() {
    clear_last_cpf();
}

#[unsafe(no_mangle)]
/// Sets the last CPF status code from a C string.
///
/// # Safety
/// `code` must be null or a valid NUL-terminated C string for the duration of the call.
pub unsafe extern "C" fn l400_set_status_cpf(code: *const c_char) {
    if code.is_null() {
        clear_last_cpf();
        return;
    }
    let code = unsafe { CStr::from_ptr(code) }.to_string_lossy();
    set_last_cpf(&code);
}

/// Finish a generated CL program. Report an uncaught CPF once over the private
/// CALL channel; an ordinary client socket cannot publish a program return.
#[unsafe(no_mangle)]
pub extern "C" fn l400_finish_program() -> u32 {
    if LAST_CPF_CODE.get() == 0 {
        return 0;
    }
    if let Some(id) = LAST_CPF_ID.get() {
        let code = String::from_utf8_lossy(&id).into_owned();
        if std::env::var_os("L400_RUNTIME_FD").is_some() {
            // No retry: a lost response must not cause a second return/effect.
            let _ = execute_command("L400RETURNCPF", &[format!("MSGID({code})")]);
        }
    }
    1
}

static COMMAND_SESSION: std::sync::OnceLock<
    std::sync::Mutex<Option<crate::service::RuntimeSession>>,
> = std::sync::OnceLock::new();

fn execute_command(
    command: &str,
    arguments: &[String],
) -> Result<crate::service::Response, String> {
    let session = COMMAND_SESSION
        .get_or_init(|| std::sync::Mutex::new(crate::service::RuntimeSession::configured()));
    let mut session = session.lock().map_err(|_| "Command session unavailable")?;
    session
        .as_mut()
        .ok_or("L400_RUNTIME_SOCKET is required for this command")?
        .structured(command, arguments)
        .map_err(|e| e.to_string())
}

/// Borrow only the process's existing inherited channel, sharing the command mutex.
/// Socket fallback and replacing a previously initialized context are forbidden.
pub(crate) fn execute_inherited_command(
    fd: &std::ffi::OsStr,
    command: &str,
    arguments: &[String],
) -> Result<crate::service::Response, String> {
    let session = COMMAND_SESSION
        .get_or_init(|| std::sync::Mutex::new(crate::service::RuntimeSession::inherited_only()));
    let mut session = session.lock().map_err(|_| "Command session unavailable")?;
    let session = session
        .as_mut()
        .ok_or("Inherited job context unavailable")?;
    if !session.matches_inherited(fd) {
        return Err(
            "Command session is not the supplied inherited job channel; no fallback".into(),
        );
    }
    session
        .structured(command, arguments)
        .map_err(|e| e.to_string())
}

/// Called only by instrumented native RPG statements on the inherited job.
/// The reader never starts a new connection or stores sensitive values in the
/// public command result buffer.
#[doc(hidden)]
pub fn rpg_debug_stop(stop: &str) -> Result<String, String> {
    use l400_rpg_frontend::native::inspection::MAX_PACKET;
    if stop.is_empty() || stop.len() > MAX_PACKET {
        return Err("Invalid native inspection record".into());
    }
    let fd = std::env::var_os("L400_RUNTIME_FD").ok_or("No native job channel")?;
    let response = execute_inherited_command(&fd, "L400DBGSTOP", &[stop.to_owned()])?;
    if response.succeeded() && response.tables.is_empty() && response.message.len() <= 512 {
        Ok(response.message)
    } else {
        Err("Native inspection rejected".into())
    }
}

/// Execute keyword parameters through the process's persistent runtime session.
/// Values are quoted by the runtime; they cannot introduce another parameter.
///
/// # Safety
/// `command`, every keyword and every value must be valid NUL-terminated UTF-8
/// strings. For nonzero `count`, both arrays must contain `count` valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_command_keywords(
    command: *const c_char,
    count: usize,
    keywords: *const *const c_char,
    values: *const *const c_char,
) -> u32 {
    unsafe { command_keywords(command, count, keywords, values, true) }
}

/// Execute keyword parameters and retain results without printing command output.
/// Uses the same authenticated persistent session as `l400_command_keywords`.
///
/// # Safety
/// All strings and arrays follow the pointer requirements of `l400_command_keywords`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_command_keywords_silent(
    command: *const c_char,
    count: usize,
    keywords: *const *const c_char,
    values: *const *const c_char,
) -> u32 {
    unsafe { command_keywords(command, count, keywords, values, false) }
}

unsafe fn command_keywords(
    command: *const c_char,
    count: usize,
    keywords: *const *const c_char,
    values: *const *const c_char,
    print: bool,
) -> u32 {
    clear_last_cpf();
    let result = (|| -> Result<crate::service::Response, String> {
        if command.is_null()
            || count > 256
            || (count != 0 && (keywords.is_null() || values.is_null()))
        {
            return Err("Invalid command arguments".into());
        }
        let command = unsafe { CStr::from_ptr(command) }
            .to_str()
            .map_err(|e| e.to_string())?;
        let mut arguments = Vec::with_capacity(count);
        for index in 0..count {
            let key = unsafe { *keywords.add(index) };
            let value = unsafe { *values.add(index) };
            if key.is_null() || value.is_null() {
                return Err("Null command parameter".into());
            }
            let key = unsafe { CStr::from_ptr(key) }
                .to_str()
                .map_err(|e| e.to_string())?;
            let value = unsafe { CStr::from_ptr(value) }
                .to_str()
                .map_err(|e| e.to_string())?;
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                return Err("Invalid parameter name".into());
            }
            arguments.push(format!("{}({})", key, crate::cl::quote_value(value)));
        }
        execute_command(command, &arguments)
    })();
    match result {
        Ok(response) => {
            set_last_cpf(&response.code);
            if print {
                println!("{} {}", response.code, response.message);
            }
            crate::ffi_result::store(response);
        }
        Err(error) => {
            set_last_cpf("CPF9898");
            if print {
                eprintln!("CPF9898 {error}");
            }
            crate::ffi_result::store_error(error);
        }
    }
    l400_last_cpf_code()
}

/// Execute one CL command from a length-delimited UTF-8 buffer, without printing.
/// Trailing COBOL space padding is accepted. Uses the shared command grammar and
/// the same persistent connection as `l400_command_keywords`.
///
/// # Safety
/// `source` must point to `length` readable bytes for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_command_buffer(source: *const u8, length: u32) -> u32 {
    clear_last_cpf();
    let result = (|| -> Result<crate::service::Response, String> {
        if source.is_null() || length == 0 || length as usize > crate::service::MAX_FRAME {
            return Err("Invalid command buffer".into());
        }
        let bytes = unsafe { std::slice::from_raw_parts(source, length as usize) };
        let source = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let tokens = crate::cl::tokenize(source).map_err(|e| e.to_string())?;
        let (command, arguments) = tokens.split_first().ok_or("Empty command")?;
        crate::cl::validate_arguments(arguments).map_err(|e| e.to_string())?;
        execute_command(command, arguments)
    })();
    match result {
        Ok(response) => {
            set_last_cpf(&response.code);
            crate::ffi_result::store(response);
        }
        Err(error) => {
            set_last_cpf("CPF9898");
            crate::ffi_result::store_error(error);
        }
    }
    l400_last_cpf_code()
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_runtime_configured() -> bool {
    // Binding is process-lifetime, including a closed session. Environment
    // removal must not switch authenticated wrappers to local operations.
    COMMAND_SESSION
        .get()
        .is_some_and(|session| session.lock().map_or(true, |state| state.is_some()))
        || std::env::var_os("L400_RUNTIME_SOCKET").is_some()
        || std::env::var_os("L400_RUNTIME_FD").is_some()
}

/// Invoke a cataloged program with UTF-8 character arguments in the current job.
///
/// # Safety
/// `program` and all `count` elements of `arguments` must point to valid
/// NUL-terminated UTF-8 strings; the array may be null only when count is zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_call_program(
    program: *const c_char,
    count: u32,
    arguments: *const *const c_char,
) -> u32 {
    clear_last_cpf();
    let result = (|| -> Result<crate::service::Response, String> {
        if program.is_null() || count > 64 || (count != 0 && arguments.is_null()) {
            return Err("Invalid CALL arguments".into());
        }
        let program = unsafe { CStr::from_ptr(program) }
            .to_str()
            .map_err(|e| e.to_string())?;
        let mut values = Vec::new();
        for index in 0..count as usize {
            let value = unsafe { *arguments.add(index) };
            if value.is_null() {
                return Err("Null CALL argument".into());
            }
            values.push(crate::cl::quote_value(
                unsafe { CStr::from_ptr(value) }
                    .to_str()
                    .map_err(|e| e.to_string())?,
            ));
        }
        let mut fields = vec![format!("PGM({})", crate::cl::quote_value(program))];
        if !values.is_empty() {
            fields.push(format!("PARM({})", values.join(" ")));
        }
        execute_command("CALL", &fields)
    })();
    match result {
        Ok(response) => {
            set_last_cpf(&response.code);
            println!("{} {}", response.code, response.message);
            crate::ffi_result::store(response);
        }
        Err(error) => {
            set_last_cpf("CPF9898");
            crate::ffi_result::store_error(error);
        }
    }
    l400_last_cpf_code()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_alphanumeric_status_is_not_an_alias_or_generic_filter() {
        set_last_cpf("CPF12AB");
        assert_eq!(l400_last_cpf_code(), 1);
        assert!(status_matches_cpf("CPF12AB"));
        assert!(status_matches_cpf("cpf12ab"));
        assert!(status_matches_cpf("CPF0000"));
        for filter in [
            "CPF0001", "CPF1200", "APP0001", "BOGUS", "", "*ALL", "CPF@@@@", "CPF",
        ] {
            assert!(!status_matches_cpf(filter));
        }
        clear_last_cpf();
        assert!(!status_matches_cpf("CPF0000"));
        assert!(!status_matches_cpf("CPF12AB"));
        set_last_cpf("2204");
        assert_eq!(l400_last_cpf_code(), 2204);
        assert!(status_matches_cpf("CPF2204"));
        assert!(!status_matches_cpf("CPF0001"));
        set_last_cpf("invalid");
        assert_eq!(l400_last_cpf_code(), 1);
        assert!(status_matches_cpf("CPF0001"));
        assert!(!status_matches_cpf("invalid"));
        clear_last_cpf();
    }
    #[test]
    fn exact_status_is_thread_local_and_invalid_ffi_filters_fail_closed() {
        set_last_cpf("CPF12AB");
        std::thread::spawn(|| {
            assert!(!status_matches_cpf("CPF12AB"));
            set_last_cpf("CPF0001");
            assert!(status_matches_cpf("CPF0001"));
            clear_last_cpf();
            assert!(!status_matches_cpf("CPF0001"));
        })
        .join()
        .unwrap();
        assert!(status_matches_cpf("CPF12AB"));
        unsafe {
            assert!(!l400_status_matches_cpf(std::ptr::null()));
            assert!(!l400_status_matches_cpf(c"\xff".as_ptr()));
        }
        clear_last_cpf();
    }
    #[test]
    fn status_is_not_shared_between_concurrent_callers() {
        set_last_cpf("CPF2204");
        std::thread::spawn(|| {
            assert_eq!(l400_last_cpf_code(), 0);
            set_last_cpf("CPF9801");
        })
        .join()
        .unwrap();
        assert_eq!(l400_last_cpf_code(), 2204);
        clear_last_cpf();
    }

    #[test]
    fn nonnumeric_status_must_not_become_success() {
        set_last_cpf("CPF12AB");
        assert_ne!(l400_last_cpf_code(), 0);
        clear_last_cpf();
    }

    #[test]
    fn invalid_command_buffers_fail_before_opening_a_session() {
        for source in [
            b"".as_slice(),
            b" ",
            b"RUNSQL SQL('open)",
            b"SESSION\0",
            b"\xff",
        ] {
            assert_eq!(
                unsafe { l400_command_buffer(source.as_ptr(), source.len() as u32) },
                9898
            );
            let mut message = [0u8; 256];
            let mut length = 0;
            assert_eq!(
                unsafe {
                    crate::ffi_result::l400_result_message(message.as_mut_ptr(), 256, &mut length)
                },
                0
            );
            assert!(length > 0);
        }
        assert_eq!(unsafe { l400_command_buffer(std::ptr::null(), 1) }, 9898);
        let source = b"SESSION";
        assert_eq!(
            unsafe { l400_command_buffer(source.as_ptr(), u32::MAX) },
            9898
        );
        clear_last_cpf();
    }
}
