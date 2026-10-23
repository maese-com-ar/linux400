//! Optional Linux libpq adapter. It does not create a server, role or credentials.
//! Connection ownership is explicit; no reconnect, replay or transaction control.
use crate::{Driver, Effect, Failure, Origin, Reply, Request, SqlState};
use l400_rpg_frontend::sql::HostType;
use std::{
    ffi::{CStr, CString, c_char, c_int, c_uint, c_void},
    ptr::{self, NonNull},
};

#[repr(C)]
struct PGconn {
    _private: [u8; 0],
}
#[repr(C)]
struct PGresult {
    _private: [u8; 0],
}
#[cfg(not(target_os = "linux"))]
compile_error!("postgres-libpq currently requires the qualified Linux libpq.so.5 ABI");
#[link(name = "libpq.so.5", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn PQlibVersion() -> c_int;
    fn PQconnectdbParams(
        keywords: *const *const c_char,
        values: *const *const c_char,
        expand: c_int,
    ) -> *mut PGconn;
    fn PQstatus(conn: *const PGconn) -> c_int;
    fn PQparameterStatus(conn: *const PGconn, name: *const c_char) -> *const c_char;
    fn PQisnonblocking(conn: *const PGconn) -> c_int;
    fn PQpipelineStatus(conn: *const PGconn) -> c_int;
    fn PQtransactionStatus(conn: *const PGconn) -> c_int;
    fn PQfinish(conn: *mut PGconn);
    fn PQsendQueryParams(
        conn: *mut PGconn,
        query: *const c_char,
        count: c_int,
        types: *const c_uint,
        values: *const *const c_char,
        lengths: *const c_int,
        formats: *const c_int,
        result_format: c_int,
    ) -> c_int;
    fn PQsetSingleRowMode(conn: *mut PGconn) -> c_int;
    fn PQgetResult(conn: *mut PGconn) -> *mut PGresult;
    fn PQclear(result: *mut PGresult);
    fn PQresultStatus(result: *const PGresult) -> c_int;
    fn PQresultErrorField(result: *const PGresult, field: c_int) -> *mut c_char;
    fn PQresultErrorMessage(result: *const PGresult) -> *mut c_char;
    fn PQnfields(result: *const PGresult) -> c_int;
    fn PQntuples(result: *const PGresult) -> c_int;
    fn PQgetisnull(result: *const PGresult, row: c_int, column: c_int) -> c_int;
    fn PQgetlength(result: *const PGresult, row: c_int, column: c_int) -> c_int;
    fn PQgetvalue(result: *const PGresult, row: c_int, column: c_int) -> *mut c_char;
    fn PQcmdTuples(result: *mut PGresult) -> *mut c_char;
}
pub fn library_version() -> i32 {
    // SAFETY: this function reads libpq's version and does not connect.
    unsafe { PQlibVersion() }
}
struct ResultGuard(NonNull<PGresult>);
impl Drop for ResultGuard {
    fn drop(&mut self) {
        unsafe { PQclear(self.0.as_ptr()) }
    }
}
pub struct LibpqDriver {
    connection: NonNull<PGconn>,
    usable: bool,
}
impl Drop for LibpqDriver {
    fn drop(&mut self) {
        unsafe { PQfinish(self.connection.as_ptr()) }
    }
}
fn error(
    state: Option<SqlState>,
    origin: Origin,
    effect: Effect,
    message: impl Into<String>,
) -> Failure {
    let mut e = Failure::new(state, origin, effect, message);
    e.backend = Some("PostgreSQL/libpq".into());
    e
}
fn nul() -> Failure {
    error(
        Some(SqlState::ARGUMENT),
        Origin::Dialect,
        Effect::NotSent,
        "SQL/parameter text contains NUL",
    )
}
impl LibpqDriver {
    /// Open exactly the caller's explicit connection string, with a five-second
    /// connection timeout. No default connection, server setup or credential files.
    /// This is not an installed Linux/400 job identity or its existing transaction.
    pub fn connect(connection: &str) -> Result<Self, Failure> {
        if connection.trim().is_empty() {
            return Err(error(
                Some(SqlState::ARGUMENT),
                Origin::Transport,
                Effect::NotSent,
                "Explicit authorized test connection is required",
            ));
        }
        let value = CString::new(connection).map_err(|_| nul())?;
        let keys = [c"dbname".as_ptr(), c"connect_timeout".as_ptr(), ptr::null()];
        let values = [value.as_ptr(), c"5".as_ptr(), ptr::null()];
        // SAFETY: NUL-terminated keyword/value arrays live through this synchronous call.
        let raw = unsafe { PQconnectdbParams(keys.as_ptr(), values.as_ptr(), 1) };
        unsafe { Self::from_owned_connection(raw.cast()) }
    }
    /// Attach an already established caller-owned libpq session, without reconnecting.
    /// # Safety
    /// `raw` must be a live PGconn from this libpq ABI, exclusively transferred here.
    /// No aliases or outstanding request may use it. Ownership transfers even
    /// if validation returns Err. Existing idle transactions are preserved.
    pub unsafe fn from_owned_connection(raw: *mut c_void) -> Result<Self, Failure> {
        let connection = NonNull::new(raw.cast()).ok_or_else(|| {
            error(
                None,
                Origin::Transport,
                Effect::NotSent,
                "libpq could not allocate a connection",
            )
        })?;
        let driver = Self {
            connection,
            usable: true,
        };
        if unsafe { PQstatus(connection.as_ptr()) } != 0 {
            // Do not echo a connection string or authentication details.
            return Err(error(
                Some(SqlState::parse("08001").expect("state")),
                Origin::Transport,
                Effect::NotSent,
                "PostgreSQL connection failed; connection details withheld",
            ));
        }
        driver.check_contract()?;
        Ok(driver)
    }
    fn check_contract(&self) -> Result<(), Failure> {
        let connection = self.connection;
        if unsafe { PQstatus(connection.as_ptr()) } != 0 {
            return Err(error(
                Some(SqlState::CONNECTION),
                Origin::Transport,
                Effect::NotSent,
                "Connection unavailable before dispatch",
            ));
        }
        if library_version() < 170000
            || unsafe { PQisnonblocking(connection.as_ptr()) } != 0
            || unsafe { PQpipelineStatus(connection.as_ptr()) } != 0
            || unsafe { PQtransactionStatus(connection.as_ptr()) } == 1
        {
            return Err(error(
                Some(SqlState::UNSUPPORTED),
                Origin::Transport,
                Effect::NotSent,
                "Requires libpq17+, a blocking connection, no pipeline and no outstanding request",
            ));
        }
        for (name, expected) in [
            (c"standard_conforming_strings", b"on".as_slice()),
            (c"client_encoding", b"UTF8".as_slice()),
        ] {
            let value = unsafe { PQparameterStatus(connection.as_ptr(), name.as_ptr()) };
            if value.is_null() || unsafe { CStr::from_ptr(value) }.to_bytes() != expected {
                return Err(error(
                    Some(SqlState::UNSUPPORTED),
                    Origin::Dialect,
                    Effect::NotSent,
                    "Requires reported standard_conforming_strings=on and client_encoding=UTF8; settings were not changed",
                ));
            }
        }
        Ok(())
    }
    fn stopped(&mut self, state: SqlState, message: &str) -> Failure {
        self.usable = false;
        error(Some(state), Origin::Session, Effect::Unknown, message)
    }
}
impl Driver for LibpqDriver {
    fn backend(&self) -> &str {
        "PostgreSQL/libpq"
    }
    fn is_usable(&self) -> bool {
        self.usable
    }
    fn placeholder(&self, ordinal: usize, kind: HostType) -> Result<String, Failure> {
        if !(1..=256).contains(&ordinal) {
            return Err(error(
                Some(SqlState::ARGUMENT),
                Origin::Dialect,
                Effect::NotSent,
                "Invalid parameter ordinal",
            ));
        }
        let base = format!("(${ordinal}::text)");
        Ok(match kind {
            HostType::Character(_) => base,
            HostType::Decimal { .. } => format!("{base}::numeric"),
            HostType::SmallInt => format!("{base}::smallint"),
            HostType::Boolean => format!("{base}::boolean"),
        })
    }
    fn execute(&mut self, request: Request<'_>) -> Result<Reply, Failure> {
        if !self.usable {
            return Err(error(
                Some(SqlState::CLOSED),
                Origin::Transport,
                Effect::NotSent,
                "Connection unavailable; no request sent",
            ));
        }
        if let Err(e) = self.check_contract() {
            self.usable = false;
            return Err(e);
        }
        if request.query.len() > 131072 || request.parameters.len() > 256 {
            return Err(error(
                Some(SqlState::LIMIT),
                Origin::Session,
                Effect::NotSent,
                "Request exceeds bounded query/parameter limits",
            ));
        }
        let query = CString::new(request.query).map_err(|_| nul())?;
        let values = request
            .parameters
            .iter()
            .map(|p| {
                p.text
                    .as_ref()
                    .map(|s| CString::new(s.as_bytes()))
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| nul())?;
        let pointers = values
            .iter()
            .map(|v| v.as_ref().map_or(ptr::null(), |v| v.as_ptr()))
            .collect::<Vec<_>>();
        let conn = self.connection.as_ptr();
        // SAFETY: exclusive PGconn; C strings and arrays survive the call, NULL
        // values represent typed NULL, result_format=0 requests text columns.
        let sent = unsafe {
            PQsendQueryParams(
                conn,
                query.as_ptr(),
                pointers.len() as c_int,
                ptr::null(),
                if pointers.is_empty() {
                    ptr::null()
                } else {
                    pointers.as_ptr()
                },
                ptr::null(),
                ptr::null(),
                0,
            )
        };
        if sent != 1 {
            self.usable = false;
            return Err(error(
                Some(SqlState::CONNECTION),
                Origin::Transport,
                Effect::Unknown,
                "Dispatch failed; no automatic reconnect or replay",
            ));
        }
        if unsafe { PQsetSingleRowMode(conn) } != 1 {
            return Err(self.stopped(
                SqlState::UNSUPPORTED,
                "Could not enable single-row mode; session unavailable",
            ));
        }
        let mut rows = vec![];
        let mut columns = None;
        let mut command = None;
        let mut terminal = false;
        let mut failure = None;
        let mut bytes = 0_usize;
        // SAFETY: synchronous libpq result retrieval for the exclusively held connection.
        while let Some(raw) = NonNull::new(unsafe { PQgetResult(conn) }) {
            let result = ResultGuard(raw);
            let r = result.0.as_ptr();
            let status = unsafe { PQresultStatus(r) };
            match status {
                9 | 2 => {
                    let count = unsafe { PQnfields(r) };
                    if count < 0
                        || count as usize > request.limits.columns
                        || count as usize != request.expected_columns
                    {
                        return Err(self.stopped(
                            SqlState::COUNT,
                            "Result columns differ from INTO; remaining stream not replayed",
                        ));
                    }
                    columns = Some(count as usize);
                    if status == 2 {
                        if terminal || unsafe { PQntuples(r) } != 0 {
                            return Err(
                                self.stopped(SqlState::PROTOCOL, "Unexpected terminal row result")
                            );
                        }
                        terminal = true;
                        continue;
                    }
                    if terminal || unsafe { PQntuples(r) } != 1 {
                        return Err(self.stopped(SqlState::PROTOCOL, "Invalid single-row result"));
                    }
                    if !rows.is_empty() {
                        return Err(self.stopped(SqlState::CARDINALITY,"SELECT INTO returned multiple rows; session unavailable until explicitly disposed"));
                    }
                    let mut row = vec![];
                    for c in 0..count {
                        if unsafe { PQgetisnull(r, 0, c) } != 0 {
                            row.push(None);
                            continue;
                        }
                        let length = unsafe { PQgetlength(r, 0, c) };
                        if length < 0 || length as usize > request.limits.cell_bytes {
                            return Err(self.stopped(SqlState::LIMIT, "Result cell exceeds limit"));
                        }
                        bytes = bytes
                            .checked_add(length as usize)
                            .ok_or_else(|| self.stopped(SqlState::LIMIT, "Result size overflow"))?;
                        if bytes > request.limits.result_bytes {
                            return Err(self.stopped(SqlState::LIMIT, "Result bytes exceed limit"));
                        }
                        let value = unsafe { PQgetvalue(r, 0, c) };
                        if value.is_null() {
                            return Err(
                                self.stopped(SqlState::PROTOCOL, "NULL non-NULL result pointer")
                            );
                        }
                        // SAFETY: libpq owns length readable bytes until ResultGuard drops.
                        let text = std::str::from_utf8(unsafe {
                            std::slice::from_raw_parts(value.cast::<u8>(), length as usize)
                        })
                        .map_err(|_| self.stopped(SqlState::DATA, "Result text is not UTF-8"))?;
                        row.push(Some(text.to_string()));
                    }
                    rows.push(row);
                }
                1 => {
                    if terminal {
                        return Err(
                            self.stopped(SqlState::PROTOCOL, "Multiple terminal command results")
                        );
                    }
                    let value = unsafe { PQcmdTuples(r) };
                    if value.is_null() {
                        return Err(self.stopped(SqlState::PROTOCOL, "Missing command row count"));
                    }
                    let text = unsafe { CStr::from_ptr(value) }.to_bytes();
                    let count = std::str::from_utf8(text)
                        .ok()
                        .and_then(|s| s.parse::<u64>().ok())
                        .ok_or_else(|| {
                            self.stopped(SqlState::PROTOCOL, "Invalid command row count")
                        })?;
                    command = Some(count);
                    terminal = true;
                }
                5 => {
                    return Err(self.stopped(
                        SqlState::PROTOCOL,
                        "libpq reported an invalid server response; session unavailable",
                    ));
                }
                6..=7 => {
                    // PG_DIAG_SQLSTATE is protocol field 'C', not severity field 'S'.
                    let code = unsafe { PQresultErrorField(r, b'C' as c_int) };
                    let state = if code.is_null() {
                        None
                    } else {
                        unsafe { CStr::from_ptr(code) }
                            .to_str()
                            .ok()
                            .and_then(|s| SqlState::parse(s).ok())
                    };
                    let message = unsafe { PQresultErrorMessage(r) };
                    let message = if message.is_null() {
                        "PostgreSQL error without message".into()
                    } else {
                        let bytes = unsafe { CStr::from_ptr(message) }.to_bytes();
                        String::from_utf8_lossy(&bytes[..bytes.len().min(8192)])
                            .trim()
                            .to_string()
                    };
                    let (origin, effect) = if state.is_some() {
                        (Origin::Backend, Effect::ServerReported)
                    } else {
                        self.usable = false;
                        (Origin::Transport, Effect::Unknown)
                    };
                    failure = Some(error(state, origin, effect, message));
                    terminal = true;
                }
                _ => {
                    return Err(self.stopped(
                        SqlState::UNSUPPORTED,
                        "Unsupported result/COPY mode; session unavailable",
                    ));
                }
            }
        }
        let connected = unsafe { PQstatus(conn) } == 0;
        if let Some(mut e) = failure {
            if !connected {
                self.usable = false;
                e.effect = Effect::Unknown;
            }
            return Err(e);
        }
        if !connected {
            self.usable = false;
            return Err(error(
                Some(SqlState::CONNECTION),
                Origin::Transport,
                Effect::Unknown,
                "Connection lost while reading results",
            ));
        }
        if !terminal {
            return Err(self.stopped(SqlState::PROTOCOL, "Missing terminal result"));
        }
        if let Some(affected_rows) = command {
            Ok(Reply::Command { affected_rows })
        } else {
            Ok(Reply::Rows {
                columns: columns.unwrap_or(0),
                rows,
            })
        }
    }
}
