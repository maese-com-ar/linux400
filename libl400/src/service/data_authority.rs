//! Issued by the actual authenticated Session, never imported from UID/job labels.
use super::*;

#[derive(Clone)]
pub(crate) struct DataAuthority {
    uid: u32,
    job_id: String,
    context: Option<crate::context::ExecutionContext>,
    lifetime: Option<lifetime::Lease>,
}
impl DataAuthority {
    pub(super) fn for_session(session: &Session) -> io::Result<Self> {
        session.writer_live()?;
        activation::binder::imports::resources::host::lifecycle::verify_original(
            &session.lifetime,
            session,
        )
        .map_err(io::Error::other)?;
        if session.context.identity.uid != session.peer.uid {
            return Err(invalid("Authenticated database Session identity changed"));
        }
        Ok(Self {
            uid: session.peer.uid,
            job_id: session.job_id.clone(),
            context: Some(session.context.clone()),
            lifetime: Some(session.lifetime.clone()),
        })
    }
    pub(crate) fn standalone(uid: u32, job_id: &str) -> io::Result<Self> {
        crate::storage::ResourceLease::require_standalone_scope()?;
        Ok(Self {
            uid,
            job_id: job_id.into(),
            context: None,
            lifetime: None,
        })
    }
    pub(crate) fn uid(&self) -> u32 {
        self.uid
    }
    pub(crate) fn job_id(&self) -> &str {
        &self.job_id
    }
    pub(crate) fn check(&self) -> io::Result<()> {
        match &self.lifetime {
            None => crate::storage::ResourceLease::require_standalone_scope(),
            Some(original) => {
                original.check()?;
                if let Some(caller) = crate::storage::runtime_lifetime()
                    && !caller.same_original(original)
                {
                    return Err(invalid("Database Job belongs to another Original"));
                }
                if let (Some(current), Some(expected)) = (crate::context::current(), &self.context)
                    && (current.root != expected.root
                        || current.identity != expected.identity
                        || current.qtemp != expected.qtemp)
                {
                    return Err(invalid("Database Job authenticated context changed"));
                }
                Ok(())
            }
        }
    }
    pub(crate) fn check_database(&self, original: Option<&lifetime::Lease>) -> io::Result<()> {
        match (&self.lifetime, original) {
            (None, None) => {}
            (Some(issued), Some(expected)) if issued.same_original(expected) => {}
            _ => return Err(invalid("Database authority Original mismatch; no adoption")),
        }
        self.check()
    }
}

/// Non-owning producer identity, never an authority or a lease.
pub(crate) struct DataOrigin {
    uid: u32,
    job_id: String,
    original: super::lifetime::WeakOriginal,
}
impl DataAuthority {
    pub(crate) fn close_origin(&self) -> Option<DataOrigin> {
        self.lifetime.as_ref().map(|original| DataOrigin {
            uid: self.uid,
            job_id: self.job_id.clone(),
            original: original.downgrade(),
        })
    }
}
impl DataOrigin {
    pub(super) fn matches(&self, viewer: &Session, job_id: &str, uid: u32) -> io::Result<bool> {
        viewer.lifetime.check_root(&viewer.context.root)?;
        if let Some(current) = crate::storage::runtime_lifetime()
            && !current.same_original(&viewer.lifetime)
        {
            return Err(invalid(
                "SQL close observation belongs to another Original scope",
            ));
        }
        Ok(self.uid == uid && self.job_id == job_id && self.original.matches(&viewer.lifetime))
    }
}
