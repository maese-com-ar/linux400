//! Persistent client context. A transport failure is terminal for this context:
//! reconnecting silently would replace QTEMP and lose transaction ownership.
use super::{Client, Response};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
enum State {
    New,
    Inherited(String),
    Connected(Client),
    Closed,
}

#[derive(Debug)]
pub struct RuntimeSession {
    socket: PathBuf,
    state: State,
    inherited_descriptor: Option<String>,
}

impl RuntimeSession {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self {
            socket: socket.into(),
            state: State::New,
            inherited_descriptor: None,
        }
    }

    pub fn configured() -> Option<Self> {
        if let Some(fd) = std::env::var_os("L400_RUNTIME_FD") {
            return Some(Self {
                socket: "<inherited job channel>".into(),
                state: State::Inherited(fd.to_string_lossy().into_owned()),
                inherited_descriptor: Some(fd.to_string_lossy().into_owned()),
            });
        }
        std::env::var_os("L400_RUNTIME_SOCKET").map(Self::new)
    }

    pub(crate) fn inherited_only() -> Option<Self> {
        let descriptor = std::env::var_os("L400_RUNTIME_FD")?
            .to_string_lossy()
            .into_owned();
        Some(Self {
            socket: "<inherited job channel>".into(),
            state: State::Inherited(descriptor.clone()),
            inherited_descriptor: Some(descriptor),
        })
    }
    pub(crate) fn matches_inherited(&self, fd: &std::ffi::OsStr) -> bool {
        self.inherited_descriptor.as_deref() == Some(fd.to_string_lossy().as_ref())
    }
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    pub fn command(&mut self, command: &str, arguments: &[String]) -> io::Result<Response> {
        self.execute(command, arguments, false)
    }

    pub fn structured(&mut self, command: &str, arguments: &[String]) -> io::Result<Response> {
        self.execute(command, arguments, true)
    }

    fn execute(
        &mut self,
        command: &str,
        arguments: &[String],
        structured: bool,
    ) -> io::Result<Response> {
        if matches!(self.state, State::Inherited(_)) {
            let State::Inherited(value) = std::mem::replace(&mut self.state, State::Closed) else {
                unreachable!()
            };
            let fd = value
                .parse::<i32>()
                .map_err(|_| io::Error::other("Invalid inherited job descriptor"))?;
            self.state = State::Connected(Client::inherited(fd)?);
        }
        if matches!(self.state, State::New) {
            // Failed initial connection is terminal too; the caller explicitly
            // opens a new context after deciding how to handle the failure.
            self.state = State::Closed;
            self.state = State::Connected(Client::connect(&self.socket)?);
        }
        let result = match &mut self.state {
            State::Connected(client) => client.command_with_format(command, arguments, structured),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "Runtime session ended; start a new session",
                ));
            }
        };
        if result.is_err() {
            self.close();
        }
        result
    }

    /// Terminal-facing persistent channel only, never the inherited child broker.
    pub fn call_with_display(
        &mut self,
        arguments: &[String],
        ui: &mut impl FnMut(
            &crate::display_transport::channel::DisplayFrame,
            Option<&str>,
        ) -> io::Result<crate::display_transport::channel::DisplayInput>,
    ) -> io::Result<Response> {
        if self.inherited_descriptor.is_some() {
            return Err(io::Error::other(
                "Inherited job broker is not a terminal channel; no alternative transport",
            ));
        }
        if matches!(self.state, State::New) {
            self.structured("SESSION", &[])?;
        }
        let result = match &mut self.state {
            State::Connected(client) => client.call_with_display(arguments, ui),
            _ => Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "Runtime context ended; no reconnection",
            )),
        };
        if result.is_err() {
            self.close();
        }
        result
    }
    /// An intentional terminal exit may retire its own QTEMP. Never open a
    /// new connection for this, or issue it on an inherited program channel.
    pub fn sign_off(&mut self) -> io::Result<()> {
        let previous = std::mem::replace(&mut self.state, State::Closed);
        if let State::Connected(mut client) = previous
            && self.inherited_descriptor.is_none()
        {
            let response = client.command("SIGNOFF", &[])?;
            if !response.succeeded() {
                return Err(io::Error::other(response.message));
            }
        }
        Ok(())
    }

    pub fn close(&mut self) {
        self.state = State::Closed;
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
}

impl ResultTable {
    pub fn display(&self) -> String {
        let mut lines = vec![self.columns.join("\t")];
        lines.extend(self.rows.iter().map(|row| {
            row.iter()
                .map(|value| value.as_deref().unwrap_or("<NULL>"))
                .collect::<Vec<_>>()
                .join("\t")
        }));
        lines.join("\n")
    }
}

#[derive(Default)]
pub struct CommandOutput {
    pub message: String,
    pub tables: Vec<ResultTable>,
}

impl From<String> for CommandOutput {
    fn from(message: String) -> Self {
        Self {
            message,
            tables: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::{fd::AsRawFd, unix::net::UnixStream};

    #[test]
    fn inherited_capability_is_used_once_and_never_reconnected() {
        let (mut broker, endpoint) = UnixStream::pair().unwrap();
        let fd = endpoint.as_raw_fd();
        let worker = std::thread::spawn(move || {
            let request: crate::service::Request = crate::service::read_frame(&mut broker).unwrap();
            assert_eq!(request.command, "SESSION");
            crate::service::write_frame(
                &mut broker,
                &crate::service::Response::status("CPF0000", "inherited job"),
            )
            .unwrap();
        });
        let mut session = RuntimeSession {
            socket: "/must-not-connect".into(),
            state: State::Inherited(fd.to_string()),
            inherited_descriptor: Some(fd.to_string()),
        };
        assert_eq!(
            session.command("SESSION", &[]).unwrap().message,
            "inherited job"
        );
        worker.join().unwrap();
        assert_ne!(
            unsafe { libc::fcntl(fd, libc::F_GETFD) } & libc::FD_CLOEXEC,
            0
        );
        assert!(session.command("SESSION", &[]).is_err());
        assert!(session.command("SESSION", &[]).is_err());
        for value in ["wrong", "-1", "0", "2147483647"] {
            let mut session = RuntimeSession {
                socket: "/must-not-connect".into(),
                state: State::Inherited(value.into()),
                inherited_descriptor: Some(value.into()),
            };
            assert!(session.command("SESSION", &[]).is_err());
            assert!(matches!(session.state, State::Closed));
        }
        let file = std::fs::File::open("/dev/null").unwrap();
        assert!(Client::inherited(file.as_raw_fd()).is_err());
        let (datagram, _) = std::os::unix::net::UnixDatagram::pair().unwrap();
        assert!(Client::inherited(datagram.as_raw_fd()).is_err());
    }
}

#[cfg(test)]
mod provenance_tests {
    use super::*;
    #[test]
    fn socket_context_never_adopts_an_inherited_descriptor_by_string_or_env() {
        let ordinary = RuntimeSession::new("<inherited job channel>");
        assert!(!ordinary.matches_inherited(std::ffi::OsStr::new("7")));
        let inherited = RuntimeSession {
            socket: "<inherited job channel>".into(),
            state: State::Closed,
            inherited_descriptor: Some("7".into()),
        };
        assert!(inherited.matches_inherited(std::ffi::OsStr::new("7")));
        assert!(!inherited.matches_inherited(std::ffi::OsStr::new("8")));
    }
}
