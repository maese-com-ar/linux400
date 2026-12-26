use l400::{RuntimeSessionState, session_state_path, write_session_state};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    pub user_profile: String,
    pub current_library: String,
    pub library_list: Vec<String>,
    pub last_message: Option<String>,
    pub job_id: u64,
    pub runtime_job_id: Option<String>,
    pub initial_menu: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SessionContext {
    inner: Arc<Mutex<SessionState>>,
    state_path: PathBuf,
    history: Arc<Mutex<Vec<String>>>,
    compiler_diagnostics: Arc<Mutex<Vec<l400::compiler::diagnostics::Diagnostic>>>,
    runtime: Option<Arc<Mutex<l400::service::RuntimeSession>>>,
    require_runtime: bool,
}

fn present_result(command: &str, response: &mut l400::service::Response) {
    // The wire format includes text projections for clients without table
    // support. Never copy a source member or its revision into the status bar.
    if !response.succeeded() || response.tables.is_empty() {
        return;
    }
    let summary = match command.to_ascii_uppercase().as_str() {
        "RUNSQL" | "STRSQL" if response.message.contains('\n') => "Query completed",
        "WRKMBRPDM" => "Member list refreshed",
        "DSPPFM"
            if response.tables[0]
                .columns
                .last()
                .is_some_and(|c| c == "*REVISION") =>
        {
            "Record list refreshed"
        }
        "GO" => "Menu selected",
        "L400SRC" | "STRSEU" => "Source member synchronized",
        "ADDPFM" if response.tables[0].columns == ["CONTENT", "REVISION", "SRCTYPE", "TEXT"] => {
            "Source member added"
        }
        _ => return,
    };
    response.message = summary.into();
}

impl SessionContext {
    pub fn new(job_id: u64) -> Self {
        Self::from_environment(job_id, Path::new("/etc/l400/installed"))
    }

    fn from_environment(job_id: u64, marker: &Path) -> Self {
        // An unreadable marker must not grant access to the local development path.
        let installed = marker.try_exists().unwrap_or(true);
        let required = installed || std::env::var("L400_REQUIRE_RUNTIME").as_deref() == Ok("1");
        let runtime = if required {
            // A child job descriptor is not the terminal's login channel.
            std::env::var_os("L400_RUNTIME_SOCKET")
                .map(PathBuf::from)
                .filter(|socket| {
                    std::env::var_os("L400_RUNTIME_FD").is_none()
                        && socket.is_absolute()
                        && (!installed || socket == Path::new("/run/l400/runtime.sock"))
                })
                .map(l400::service::RuntimeSession::new)
        } else {
            l400::service::RuntimeSession::configured()
        };
        Self::create(job_id, runtime, required)
    }

    pub fn with_runtime(job_id: u64, socket: PathBuf) -> Self {
        Self::create(
            job_id,
            Some(l400::service::RuntimeSession::new(socket)),
            false,
        )
    }

    fn create(
        job_id: u64,
        runtime: Option<l400::service::RuntimeSession>,
        require_runtime: bool,
    ) -> Self {
        let state = SessionState {
            user_profile: "QSECOFR".to_string(),
            current_library: "QGPL".to_string(),
            library_list: vec![
                "QGPL".to_string(),
                "QUSRSYS".to_string(),
                "QSYS".to_string(),
            ],
            last_message: None,
            job_id,
            runtime_job_id: None,
            initial_menu: None,
        };
        let state_path = session_state_path(&job_id.to_string());
        let context = Self {
            inner: Arc::new(Mutex::new(state)),
            state_path,
            history: Arc::new(Mutex::new(Vec::new())),
            compiler_diagnostics: Arc::new(Mutex::new(Vec::new())),
            runtime: runtime.map(|runtime| Arc::new(Mutex::new(runtime))),
            require_runtime,
        };
        #[cfg(not(test))]
        {
            context.apply_env();
            let _ = context.save();
        }
        context
    }

    pub fn remember_command(&self, command: &str) {
        let command = command.trim();
        if command.is_empty() {
            return;
        }
        let mut history = self.history.lock().expect("history lock poisoned");
        history.retain(|entry| entry != command);
        history.insert(0, command.to_string());
        history.truncate(100);
    }

    pub fn retrieve_command(&self, index: usize) -> Option<String> {
        self.history
            .lock()
            .expect("history lock poisoned")
            .get(index)
            .cloned()
    }

    pub fn snapshot(&self) -> SessionState {
        self.inner.lock().expect("session lock poisoned").clone()
    }

    pub fn sign_on(&self, user_profile: &str) -> Result<(), String> {
        if self.uses_runtime() {
            let response = self.execute_runtime("SESSION", &[])?;
            if !response.succeeded() {
                return Err("Runtime refused the session.".into());
            }
            let info = response.session.ok_or("Runtime omitted session identity")?;
            if info.uid != l400::identity::current_uid()
                || !info.profile.eq_ignore_ascii_case(user_profile)
            {
                return Err("Runtime identity differs from the signed-on account.".into());
            }
            let initial = match response.tables.as_slice() {
                [] => None,
                [table]
                    if table.columns == ["INITIAL_MENU"]
                        && table.rows.len() == 1
                        && table.rows[0].len() == 1 =>
                {
                    match table.rows[0][0].as_deref() {
                        Some(name @ ("*INL" | "*UNAVAILABLE")) => Some(name.to_owned()),
                        _ => return Err("Invalid runtime initial menu".into()),
                    }
                }
                _ => return Err("Invalid sign-on response".into()),
            };
            self.inner
                .lock()
                .expect("session lock poisoned")
                .initial_menu = initial;
            return Ok(());
        }
        {
            let mut state = self.inner.lock().expect("session lock poisoned");
            state.user_profile = user_profile.trim().to_uppercase();
            state.current_library = "QGPL".to_string();
            state.library_list = vec![
                "QGPL".to_string(),
                "QUSRSYS".to_string(),
                "QSYS".to_string(),
            ];
            state.last_message = Some(format!("Signed on as {}", state.user_profile));
        }
        self.apply_env();
        let _ = self.save();
        Ok(())
    }

    pub fn uses_runtime(&self) -> bool {
        // Missing configuration is an error, never permission to use local data.
        self.require_runtime || self.runtime.is_some()
    }

    /// Menu visibility is a hint. Verify the job before entering either path.
    pub(crate) fn order_action(
        &self,
        action: crate::screens::main_menu::OrderAction,
        wide: bool,
        display: &mut impl l400::display_exchange::DisplayTransport,
    ) -> Result<String, String> {
        use crate::screens::main_menu::OrderAction;
        let signed = self.snapshot();
        let mut runtime = self
            .runtime
            .as_ref()
            .ok_or("Orders require an authenticated runtime.")?
            .lock()
            .map_err(|_| "Runtime connection unavailable")?;
        let reply = runtime
            .structured("SESSION", &[])
            .map_err(|e| e.to_string())?;
        let info = reply
            .session
            .as_ref()
            .ok_or("Missing order session identity")?;
        if !reply.succeeded()
            || signed.runtime_job_id.as_ref() != Some(&info.job_id)
            || signed.user_profile != info.profile
            || info.uid != l400::identity::current_uid()
        {
            return Err("Order session changed. Sign on again.".into());
        }
        match action {
            OrderAction::Enter => l400::orders::enter(&mut runtime, wide, display),
            OrderAction::Install => {
                use l400::orders::kit::{Options, provision};
                let socket = Path::new("/run/l400/runtime.sock");
                if info.uid != 0
                    || info.profile != "QSECOFR"
                    || runtime.socket() != socket
                    || std::env::var_os("L400_RUNTIME_SOCKET").as_deref()
                        != Some(socket.as_os_str())
                    || std::env::var_os("L400_RUNTIME_FD").is_some()
                    || std::fs::read_to_string("/etc/l400/installed")
                        .as_deref()
                        .ok()
                        != Some("installed-pg19\n")
                {
                    return Err("Install ORDAPP from the installed QSECOFR console.".into());
                }
                provision(
                    Path::new("/opt/l400/examples/order_entry"),
                    Options {
                        search: true,
                        report: true,
                        forms: true,
                        daily: true,
                    },
                    true,
                )?;
                Ok("ORDAPP installed. Review operator grants. Sample customers C1 and C2.".into())
            }
        }
    }

    pub fn execute_runtime(
        &self,
        command: &str,
        arguments: &[String],
    ) -> Result<l400::service::Response, String> {
        let compilation = matches!(
            command.to_ascii_uppercase().as_str(),
            "CRTPGM"
                | "CRTCLPGM"
                | "CRTCBLPGM"
                | "CRTRPGPGM"
                | "CRTCMOD"
                | "CRTCLMOD"
                | "CRTCBLMOD"
                | "CRTPF"
                | "CRTLF"
                | "CRTDSPF"
                | "CRTPRTF"
        );
        if compilation && let Ok(mut records) = self.compiler_diagnostics.lock() {
            records.clear();
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or("Runtime service is not configured")?;
        let mut response = runtime
            .lock()
            .map_err(|_| "Runtime connection unavailable")?
            .structured(command, arguments)
            .map_err(|e| e.to_string())?;
        present_result(command, &mut response);
        {
            let mut state = self
                .inner
                .lock()
                .map_err(|_| "Session context unavailable")?;
            if let Some(info) = &response.session {
                if state
                    .runtime_job_id
                    .as_ref()
                    .is_some_and(|job| job != &info.job_id)
                    && let Ok(mut records) = self.compiler_diagnostics.lock()
                {
                    records.clear();
                }
                state.user_profile = info.profile.clone();
                state.current_library = info.current_library.clone();
                state.library_list = info.library_list.clone();
                state.runtime_job_id = Some(info.job_id.clone());
            }
            state.last_message = Some(format!(
                "{} {}",
                response.code,
                response.message.lines().next().unwrap_or_default()
            ));
        }
        if compilation && let Ok(mut records) = self.compiler_diagnostics.lock() {
            let tables: Vec<_> = response
                .tables
                .iter()
                .filter(|t| {
                    t.columns
                        .iter()
                        .map(String::as_str)
                        .eq(l400::compiler::diagnostics::COLUMNS.iter().copied())
                })
                .collect();
            if tables.len() == 1 {
                *records = l400::compiler::diagnostics::from_table(tables[0]).unwrap_or_default();
            }
        }
        if response.succeeded() {
            Ok(response)
        } else {
            Err(format!("{} {}", response.code, response.message))
        }
    }

    /// The runtime mutex owns one reader/writer across the full DSPF handoff.
    /// UI callback cannot issue a nested catalog/SQL command on that channel.
    pub fn call_runtime_display(
        &self,
        arguments: &[String],
        ui: &mut impl FnMut(
            &l400::display_transport::channel::DisplayFrame,
            Option<&str>,
        ) -> std::io::Result<l400::display_transport::channel::DisplayInput>,
    ) -> Result<l400::service::Response, String> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or("Runtime service is not configured")?;
        let response = runtime
            .lock()
            .map_err(|_| "Runtime connection unavailable")?
            .call_with_display(arguments, ui)
            .map_err(|e| e.to_string())?;
        let mut state = self
            .inner
            .lock()
            .map_err(|_| "Session context unavailable")?;
        if let Some(info) = &response.session {
            state.user_profile = info.profile.clone();
            state.current_library = info.current_library.clone();
            state.library_list = info.library_list.clone();
            state.runtime_job_id = Some(info.job_id.clone());
        }
        state.last_message = Some(format!("{} {}", response.code, response.message));
        if response.succeeded() {
            Ok(response)
        } else {
            Err(format!("{} {}", response.code, response.message))
        }
    }
    /// Only the last compilation in this authenticated session; never persisted.
    pub fn source_diagnostics(&self) -> Vec<l400::compiler::diagnostics::Diagnostic> {
        self.compiler_diagnostics
            .lock()
            .map(|r| r.clone())
            .unwrap_or_default()
    }

    pub fn catalog_objects(
        &self,
        command: &str,
        arguments: &[String],
    ) -> Result<Vec<std::collections::BTreeMap<String, String>>, String> {
        let response = self.execute_runtime(command, arguments)?;
        let table = response
            .tables
            .first()
            .ok_or("Runtime omitted catalog result")?;
        table
            .rows
            .iter()
            .map(|row| {
                if row.len() != table.columns.len() {
                    return Err("Invalid catalog row".into());
                }
                Ok(table
                    .columns
                    .iter()
                    .cloned()
                    .zip(row.iter().map(|cell| cell.clone().unwrap_or_default()))
                    .collect())
            })
            .collect()
    }

    pub fn sign_off(&self) {
        self.history.lock().expect("history lock poisoned").clear();
        if let Ok(mut records) = self.compiler_diagnostics.lock() {
            records.clear();
        }
        if self.uses_runtime() {
            let mut message = "Signed off".to_string();
            if let Some(runtime) = &self.runtime
                && let Ok(mut runtime) = runtime.lock()
            {
                let socket = runtime.socket().to_path_buf();
                if runtime.sign_off().is_err() {
                    message = "Signed off. Temporary storage retirement was not confirmed.".into();
                }
                *runtime = l400::service::RuntimeSession::new(socket);
            }
            let mut state = self.inner.lock().expect("session lock poisoned");
            state.runtime_job_id = None;
            state.initial_menu = None;
            state.last_message = Some(message);
            return;
        }
        {
            let mut state = self.inner.lock().expect("session lock poisoned");
            state.user_profile = "QSECOFR".to_string();
            state.current_library = "QGPL".to_string();
            state.library_list = vec![
                "QGPL".to_string(),
                "QUSRSYS".to_string(),
                "QSYS".to_string(),
            ];
            state.last_message = Some("Signed off".to_string());
        }
        let _ = std::fs::remove_file(&self.state_path);
        unsafe {
            std::env::remove_var("L400_USER");
            std::env::remove_var("L400_CURLIB");
            std::env::remove_var("L400_LIBLIST");
            std::env::remove_var("L400_JOB_ID");
        }
    }

    pub fn set_current_library(&self, library: &str) {
        if let Err(error) = self.change_current_library(library) {
            self.set_last_message(error);
        }
    }

    pub fn change_current_library(&self, library: &str) -> Result<(), String> {
        if self.uses_runtime() {
            self.execute_runtime(
                "CHGCURLIB",
                &[format!("LIB({})", l400::cl::quote_value(library))],
            )?;
            return Ok(());
        }
        let library = library.trim().to_uppercase();
        {
            let mut state = self.inner.lock().expect("session lock poisoned");
            state.current_library = library.clone();
            if !state
                .library_list
                .iter()
                .any(|entry| entry.eq_ignore_ascii_case(&library))
            {
                state.library_list.insert(0, library.clone());
            }
            state.last_message = Some(format!("Current library changed to {library}"));
        }
        self.apply_env();
        let _ = self.save();
        Ok(())
    }

    pub fn add_library(&self, library: &str) {
        if self.uses_runtime() {
            if let Err(error) = self.execute_runtime(
                "ADDLIBLE",
                &[format!("LIB({})", l400::cl::quote_value(library))],
            ) {
                self.set_last_message(error);
            }
            return;
        }
        let library = library.trim().to_uppercase();
        {
            let mut state = self.inner.lock().expect("session lock poisoned");
            if !state
                .library_list
                .iter()
                .any(|entry| entry.eq_ignore_ascii_case(&library))
            {
                state.library_list.insert(0, library.clone());
                state.last_message = Some(format!("{library} added to library list"));
            } else {
                state.last_message = Some(format!("{library} already in library list"));
            }
        }
        self.apply_env();
        let _ = self.save();
    }

    pub fn set_last_message(&self, message: impl Into<String>) {
        {
            let mut state = self.inner.lock().expect("session lock poisoned");
            state.last_message = Some(message.into());
        }
        let _ = self.save();
    }

    pub fn apply_env(&self) {
        if self.uses_runtime() {
            return;
        }
        let state = self.snapshot();
        unsafe {
            std::env::set_var("L400_USER", &state.user_profile);
            std::env::set_var("L400_CURLIB", &state.current_library);
            std::env::set_var("L400_LIBLIST", state.library_list.join(":"));
            std::env::set_var("L400_JOB_ID", state.job_id.to_string());
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        if self.uses_runtime() {
            return Ok(());
        }
        let state = self.snapshot();
        write_session_state(&RuntimeSessionState {
            job_id: state.job_id.to_string(),
            user_profile: state.user_profile,
            current_library: state.current_library,
            library_list: state.library_list,
            last_message: state.last_message,
        })
        .map_err(std::io::Error::other)
    }

    pub fn state_path(&self) -> &PathBuf {
        &self.state_path
    }
}

#[derive(Debug)]
pub struct SourceDocument {
    pub content: String,
    pub revision: String,
    pub source_type: String,
}
impl SessionContext {
    pub fn source_document(
        &self,
        file: &str,
        member: &str,
        update: Option<(&str, &str)>,
    ) -> Result<SourceDocument, String> {
        let mut arguments = vec![
            format!("FILE({})", l400::cl::quote_value(file)),
            format!("MBR({})", l400::cl::quote_value(member)),
        ];
        let command = if let Some((content, revision)) = update {
            arguments.push("OP(WRITE)".into());
            arguments.push(format!("CONTENT({})", l400::cl::quote_value(content)));
            arguments.push(format!("REVISION({})", l400::cl::quote_value(revision)));
            "L400SRC"
        } else {
            "STRSEU"
        };
        let response = self.execute_runtime(command, &arguments)?;
        let table = response
            .tables
            .first()
            .ok_or("Runtime omitted source document")?;
        let row = table.rows.first().ok_or("Runtime omitted source row")?;
        let get = |name: &str| -> Result<String, String> {
            let index = table
                .columns
                .iter()
                .position(|s| s == name)
                .ok_or("Runtime omitted source column")?;
            row.get(index)
                .and_then(|s| s.clone())
                .ok_or("Runtime omitted source value".into())
        };
        Ok(SourceDocument {
            content: get("CONTENT")?,
            revision: get("REVISION")?,
            source_type: get("SRCTYPE")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn sql_table_is_presented_once_and_diagnostics_survive() {
        let mut response = l400::service::Response {
            version: l400::service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "val\nSATURN\n1 row(s)\n".into(),
            session: None,
            tables: vec![l400::service::ResultTable {
                columns: vec!["val".into()],
                rows: vec![vec![Some("SATURN".into())]],
            }],
        };
        present_result("runsql", &mut response);
        assert_eq!(response.message, "Query completed");
        assert_eq!(response.tables[0].display(), "val\nSATURN");
        response.code = "CPF0001".into();
        response.message = "SQLSTATE 42501\nPermission denied".into();
        present_result("STRSQL", &mut response);
        assert_eq!(response.message, "SQLSTATE 42501\nPermission denied");
    }

    #[test]
    fn member_contents_and_revisions_are_not_status_text() {
        let mut response = l400::service::Response {
            version: l400::service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            session: None,
            message: String::new(),
            tables: vec![l400::service::ResultTable {
                columns: ["CONTENT", "REVISION", "SRCTYPE", "TEXT"]
                    .map(String::from)
                    .into(),
                rows: vec![vec![
                    Some("private code".into()),
                    Some("revision".into()),
                    None,
                    None,
                ]],
            }],
        };
        for request in ["addpfm", "L400SRC", "STRSEU", "WRKMBRPDM"] {
            response.message = response.tables[0].display();
            present_result(request, &mut response);
            assert!(!response.message.contains("private"));
            assert!(!response.message.contains("revision"));
            assert_eq!(
                response.tables[0].rows[0][0].as_deref(),
                Some("private code")
            );
        }
    }

    struct EnvGuard {
        key: &'static str,
        original: Option<OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let original = std::env::var_os(key);
            unsafe {
                std::env::set_var(key, value);
            }
            Self { key, original }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.original {
                Some(value) => unsafe {
                    std::env::set_var(self.key, value);
                },
                None => unsafe {
                    std::env::remove_var(self.key);
                },
            }
        }
    }

    #[test]
    fn required_runtime_cannot_be_replaced_by_local_state() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::required_runtime_cannot_be_replaced_by_local_state"
            ),
            || {
                let temp = tempfile::tempdir().unwrap();
                let marker = temp.path().join("installed");
                let _run = EnvGuard::set("L400_RUN_DIR", temp.path().to_str().unwrap());
                let _user = EnvGuard::set("L400_USER", "UNRELATED");
                unsafe {
                    std::env::remove_var("L400_RUNTIME_FD");
                    std::env::remove_var("L400_RUNTIME_SOCKET");
                }
                let reject = || {
                    let session = SessionContext::from_environment(42, &marker);
                    assert!(session.uses_runtime());
                    assert!(session.sign_on("QSECOFR").is_err());
                    assert!(session.change_current_library("OTHER").is_err());
                    assert!(session.snapshot().runtime_job_id.is_none());
                    session.save().unwrap();
                    assert!(!session.state_path().exists());
                    session.sign_off();
                    assert_eq!(std::env::var("L400_USER").as_deref(), Ok("UNRELATED"));
                };
                let _required = EnvGuard::set("L400_REQUIRE_RUNTIME", "1");
                reject();
                let socket = temp.path().join("missing.sock");
                let _socket = EnvGuard::set("L400_RUNTIME_SOCKET", socket.to_str().unwrap());
                reject();
                let _optional = EnvGuard::set("L400_REQUIRE_RUNTIME", "0");
                std::fs::write(&marker, "installed").unwrap();
                assert!(
                    SessionContext::from_environment(42, &marker)
                        .runtime
                        .is_none()
                );
                unsafe { std::env::remove_var("L400_RUNTIME_SOCKET") };
                reject();
            },
        );
    }

    #[test]
    fn session_updates_env_and_persists_state() {
        crate::test_support::isolated_environment_test(
            concat!(module_path!(), "::session_updates_env_and_persists_state"),
            || {
                let temp = tempfile::tempdir().expect("tempdir");
                let _guard = EnvGuard::set("L400_RUN_DIR", temp.path().to_str().unwrap());

                let session = SessionContext::new(42);
                session.sign_on("qpgmr").unwrap();
                session.set_current_library("testlib");
                session.add_library("mylib");

                assert_eq!(std::env::var("L400_USER").as_deref(), Ok("QPGMR"));
                assert_eq!(std::env::var("L400_CURLIB").as_deref(), Ok("TESTLIB"));
                assert!(
                    std::env::var("L400_LIBLIST")
                        .expect("liblist")
                        .contains("MYLIB")
                );
                assert!(session.state_path().exists());

                session.sign_off();
                assert!(!session.state_path().exists());
                assert_eq!(std::env::var("L400_USER").ok(), None);
                assert_eq!(session.snapshot().current_library, "QGPL");
            },
        );
    }
}
