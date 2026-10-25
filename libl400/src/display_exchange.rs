//! Single-use cataloged DSPF exchange over the caller's existing command session.
//! No terminal/job transport, new authority, history, installed entry or CPF writes.
use crate::service::{PROTOCOL_VERSION, Response, RuntimeSession};
use l400_dspf::{DisplayError, DisplayPlan, FieldError, Frame, Submission};
pub use l400_format_bindings::response::exchange::{
    Completion, ProgramData, Transport as DisplayTransport,
};
use l400_format_bindings::{
    BindingError, ResponseBinding,
    response::exchange::{Exchange, ExchangeError},
};
use l400_format_file::{CompiledFile, FileName, Kind};
use std::{fmt, io};
/// A trusted existing authenticated command channel. Never retry a failed request
/// or silently replace its job/identity. Response metadata are not credentials.
pub trait CatalogSession {
    fn display_snapshot(&mut self, reference: &str) -> io::Result<Response>;
}
impl CatalogSession for RuntimeSession {
    fn display_snapshot(&mut self, reference: &str) -> io::Result<Response> {
        self.structured(
            "L400DSPDSP",
            &[format!("DSPF({})", crate::cl::quote_value(reference))],
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub session: crate::scheduler::SessionId,
    pub uid: u32,
    pub profile: String,
}
#[derive(Debug)]
pub enum Error {
    Configuration(String),
    Channel(io::Error),
    Command { code: String, message: String },
    Protocol(String),
    OwnerChanged,
    DefinitionChanged,
    Binding(BindingError),
    Exchange(ExchangeError),
}
impl Error {
    /// Only a canonical CPF actually supplied by the command response. Local
    /// failures do not acquire an invented CPF or change the current thread status.
    pub fn cpf(&self) -> Option<&str> {
        if let Self::Command { code, .. } = self {
            Some(code)
        } else {
            None
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(e) => write!(f, "DSPF configuration: {e}"),
            Self::Channel(e) => write!(f, "DSPF command channel: {e}"),
            Self::Command { code, message } => write!(f, "{code}: {message}"),
            Self::Protocol(e) => write!(f, "DSPF snapshot protocol: {e}"),
            Self::OwnerChanged => {
                f.write_str("DSPF caller job/profile/UID changed; no context adoption")
            }
            Self::DefinitionChanged => f.write_str(
                "Reviewed DSPF identity/content changed; prepare a new exchange explicitly",
            ),
            Self::Binding(e) => write!(f, "DSPF binding: {e}"),
            Self::Exchange(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Channel(e) => Some(e),
            Self::Binding(e) => Some(e),
            Self::Exchange(e) => Some(e),
            _ => None,
        }
    }
}
struct Snapshot {
    model: CompiledFile,
    id: String,
    digest: String,
    owner: Owner,
}
impl Snapshot {
    fn read(catalog: &mut impl CatalogSession, reference: &str) -> Result<Self, Error> {
        let response = catalog
            .display_snapshot(reference)
            .map_err(Error::Channel)?;
        if response.version != PROTOCOL_VERSION || !crate::status::is_cpf_identifier(&response.code)
        {
            return Err(Error::Protocol(
                "Unsupported version or noncanonical command status".into(),
            ));
        }
        if !response.succeeded() {
            return Err(Error::Command {
                code: response.code,
                message: response.message,
            });
        }
        let info = response
            .session
            .ok_or_else(|| Error::Protocol("Missing caller session metadata".into()))?;
        let session = crate::scheduler::SessionId::try_from(info.job_id)
            .map_err(|e| Error::Protocol(e.to_string()))?;
        crate::object::validate_object_name(&info.profile)
            .map_err(|e| Error::Protocol(e.to_string()))?;
        let owner = Owner {
            session,
            uid: info.uid,
            profile: info.profile,
        };
        if response.tables.len() != 1 {
            return Err(Error::Protocol("One DSPF snapshot table required".into()));
        }
        let table = &response.tables[0];
        if table.columns != ["DSPF", "OBJID", "SHA256", "MANIFEST"]
            || table.rows.len() != 1
            || table.rows[0].len() != 4
        {
            return Err(Error::Protocol("Unexpected DSPF snapshot shape".into()));
        }
        let get = |i: usize| {
            table.rows[0][i]
                .as_deref()
                .ok_or_else(|| Error::Protocol("Missing DSPF snapshot cell".into()))
        };
        let manifest = get(3)?;
        if manifest.len() > l400_format_file::MAX_MANIFEST_BYTES {
            return Err(Error::Protocol("Oversize DSPF manifest".into()));
        }
        let model = CompiledFile::from_manifest(manifest.as_bytes())
            .map_err(|e| Error::Protocol(e.to_string()))?;
        if model.kind() != Kind::Display
            || model.file().to_string() != reference
            || get(0)? != reference
            || model.manifest() != manifest.as_bytes()
            || get(1)?.is_empty()
            || get(1)?.len() > 128
            || !get(1)?.bytes().all(|b| b.is_ascii_graphic())
            || crate::spool::digest(manifest.as_bytes()) != get(2)?
        {
            return Err(Error::Protocol(
                "DSPF name/type/identity/canonical-content mismatch".into(),
            ));
        }
        Ok(Self {
            model,
            id: get(1)?.into(),
            digest: get(2)?.into(),
            owner,
        })
    }
    fn revalidate(&self, catalog: &mut impl CatalogSession) -> Result<(), Error> {
        let current = Self::read(catalog, &self.model.file().to_string())?;
        if self.owner != current.owner {
            return Err(Error::OwnerChanged);
        }
        if self.id != current.id
            || self.digest != current.digest
            || self.model.manifest() != current.model.manifest()
        {
            return Err(Error::DefinitionChanged);
        }
        Ok(())
    }
}
/// A reviewed display operation, consumed on run, including every failure.
/// Caller retains its channel and records. Dropping this object performs no I/O.
pub struct CatalogedExchange {
    snapshot: Snapshot,
    exchange: Exchange,
}
impl CatalogedExchange {
    pub fn prepare(
        catalog: &mut impl CatalogSession,
        reference: &str,
        plan: DisplayPlan,
        max_events: usize,
    ) -> Result<Self, Error> {
        let (library, name) = reference
            .split_once('/')
            .ok_or_else(|| Error::Configuration("Explicit LIB/DSPF required".into()))?;
        let file = FileName::new(library, name).map_err(|e| Error::Configuration(e.to_string()))?;
        if file.library() == "QTEMP" {
            return Err(Error::Configuration(
                "Job-private compiled DSPF unsupported".into(),
            ));
        }
        let snapshot = Snapshot::read(catalog, &file.to_string())?;
        let rows = plan
            .subfile
            .as_ref()
            .map(|p| (p.format.as_str(), p.capacity));
        let binding = ResponseBinding::compile(snapshot.model.source(), &plan.format, rows)
            .map_err(Error::Binding)?;
        let exchange = Exchange::new(binding, plan, max_events).map_err(Error::Exchange)?;
        Ok(Self { snapshot, exchange })
    }
    pub fn model(&self) -> &CompiledFile {
        &self.snapshot.model
    }
    /// Exact reviewed identity; this metadata does not confer authority.
    pub fn identity(&self) -> (&str, &str) {
        (&self.snapshot.id, &self.snapshot.digest)
    }
    pub fn owner(&self) -> &Owner {
        &self.snapshot.owner
    }
    pub fn binding(&self) -> &ResponseBinding {
        self.exchange.binding()
    }
    pub fn run(
        self,
        catalog: &mut impl CatalogSession,
        data: &mut ProgramData,
        display: &mut impl DisplayTransport,
        validator: impl FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<Completion, Error> {
        self.exchange
            .validate_records(data)
            .map_err(Error::Exchange)?;
        let mut staged = data.clone();
        let completion = {
            let mut checked = Checked {
                snapshot: &self.snapshot,
                catalog,
                display,
                failure: None,
            };
            let outcome = self.exchange.run(&mut staged, &mut checked, validator);
            if let Some(error) = checked.failure.take() {
                return Err(error);
            }
            let completion = outcome.map_err(Error::Exchange)?;
            if matches!(
                &completion,
                Completion::Enter(_) | Completion::Function { .. }
            ) {
                self.snapshot.revalidate(checked.catalog)?;
            }
            completion
        };
        let copy = match &completion {
            Completion::Enter(_) => true,
            Completion::Function { response, .. } => response.data.is_some(),
            _ => false,
        };
        if copy {
            *data = staged;
        }
        Ok(completion)
    }
}
struct Checked<'a, C, T> {
    snapshot: &'a Snapshot,
    catalog: &'a mut C,
    display: &'a mut T,
    failure: Option<Error>,
}
impl<C: CatalogSession, T: DisplayTransport> Checked<'_, C, T> {
    fn check(&mut self) -> Result<(), String> {
        match self.snapshot.revalidate(self.catalog) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.failure = Some(error);
                Err("DSPF catalog boundary refused".into())
            }
        }
    }
}
impl<C: CatalogSession, T: DisplayTransport> DisplayTransport for Checked<'_, C, T> {
    fn present(&mut self, frame: &Frame, help: Option<&str>) -> Result<(), String> {
        self.check()?;
        self.display.present(frame, help)
    }
    fn read(&mut self) -> Result<l400_format_bindings::response::exchange::Input, String> {
        self.check()?;
        self.display.read()
    }
}
