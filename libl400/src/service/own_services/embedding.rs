//! Trusted, same-thread embedding. No serialized native approvals or runtime
//! discovery. The existing entry's Job owns this scope through native teardown.
use super::super::activation::binder::cobol::Runtime;
use super::*;

/// A trusted host factory supplies actual opaque reviews and, when COBOL is
/// present, the runtime it explicitly owns on the calling job thread. Factory
/// code is part of the reviewed embedding, never parsed from client/config data.
/// It must coordinate ALL libcob users through Runtime, keep reviewed dependency
/// modules resident, and obey the existing unsafe build/runtime obligations.
pub struct ReviewedEmbedding {
    factory: Box<dyn Fn() -> Result<ScopedReviews, Error> + Send + Sync>,
    current: std::sync::Mutex<std::sync::Weak<Provisioner>>,
    admissions: std::sync::Mutex<
        Option<
            super::super::activation::binder::imports::resources::host::admission::SharedAdmissions,
        >,
    >,
}
impl ReviewedEmbedding {
    pub fn new(factory: impl Fn() -> Result<ScopedReviews, Error> + Send + Sync + 'static) -> Self {
        Self {
            factory: Box::new(factory),
            current: std::sync::Mutex::new(std::sync::Weak::new()),
            admissions: std::sync::Mutex::new(None),
        }
    }
    /// Administrative metadata only. Caller still passes existing command and
    /// ALL/Admin gates; no active state, SQL facade or runtime ownership is lent.
    pub(in crate::service) fn metadata_provider(
        &self,
        session: &Session,
    ) -> io::Result<Option<Arc<Provisioner>>> {
        crate::service::activation::binder::imports::resources::host::lifecycle::verify_original(
            &session.lifetime,
            session,
        )
        .map_err(invalid)?;
        let provider = self
            .current
            .try_lock()
            .map_err(|_| invalid("Embedding metadata busy/unavailable"))?
            .upgrade();
        match provider {
            Some(p) => {
                p.owner(session).map_err(invalid)?;
                Ok(Some(p))
            }
            None => Ok(None),
        }
    }
    pub(super) fn open(&self, session: &Session) -> io::Result<Bound> {
        use crate::service::activation::binder::imports::resources::host::lifecycle::verify_original;
        verify_original(&session.lifetime, session).map_err(invalid)?;
        let owner = session.resource_owner().map_err(invalid)?;
        let lifetime = session.lifetime.clone();
        let context = session.context.clone();
        crate::storage::with_runtime_lifetime(&lifetime, || {
            crate::context::with_context(&context, || {
                let ScopedReviews {
                    services,
                    mut runtime,
                } = (self.factory)().map_err(invalid)?;
                // Own the returned runtime before any fallible postcheck, so
                // every error below attempts exact local close once, not Drop.
                let provider = (|| {
                    verify_original(&lifetime, session).map_err(invalid)?;
                    if session.resource_owner().map_err(invalid)? != owner {
                        return Err(invalid("Embedding owner changed during factory"));
                    }
                    let mut provider =
                        services.bind_scoped(&context.root, runtime.as_ref(), &lifetime)?;
                    let unique = Arc::get_mut(&mut provider)
                        .ok_or_else(|| invalid("New embedding provider unexpectedly shared"))?;
                    // No callback under these locks. Both must be acquired and
                    // all fallible checks pass before epochs/Weak publication.
                    let mut shared = self
                        .admissions
                        .try_lock()
                        .map_err(|_| invalid("Embedding admission epochs busy/unavailable"))?;
                    let mut current = self
                        .current
                        .try_lock()
                        .map_err(|_| invalid("Embedding metadata provider busy/unavailable"))?;
                    let prepared = unique.share_admissions(&shared);
                    verify_original(&lifetime, session).map_err(invalid)?;
                    if session.resource_owner().map_err(invalid)? != owner {
                        return Err(invalid("Embedding owner changed before publication"));
                    }
                    *shared = Some(prepared);
                    *current = Arc::downgrade(&provider);
                    // No fallible acceptance step follows this publication.
                    Ok(provider)
                })();
                match provider {
                    Ok(provider) => Ok(Bound {
                        provider,
                        owner,
                        runtime,
                        lifetime: lifetime.clone(),
                    }),
                    Err(error) => {
                        // Exact returned ownership, even after revocation. This
                        // does not assert closure if close fails or blocks.
                        let close = runtime.as_mut().map(Runtime::close).transpose();
                        match close {
                            Ok(_) => Err(error),
                            Err(close) => Err(invalid(format!(
                                "{error}; libcob close failed, quarantined: {close}"
                            ))),
                        }
                    }
                }
            })
        })?
    }
}
/// Deliberately !Send through Runtime; created inside the owning thread, never
/// stored in Service/Session or transferred with the Send factory configuration.
pub struct ScopedReviews {
    services: ReviewedServices,
    runtime: Option<Runtime>,
}
impl ScopedReviews {
    pub fn new(services: ReviewedServices) -> Self {
        Self {
            services,
            runtime: None,
        }
    }
    pub fn with_cobol_runtime(services: ReviewedServices, runtime: Runtime) -> Self {
        Self {
            services,
            runtime: Some(runtime),
        }
    }
}
pub(super) struct Bound {
    pub provider: Arc<Provisioner>,
    owner: crate::service::activation::Owner,
    runtime: Option<Runtime>,
    // Last: all owned provider/runtime fields die before the original lock.
    lifetime: crate::service::lifetime::Lease,
}
impl Bound {
    pub(super) fn verify(&self, session: &Session) -> io::Result<()> {
        crate::service::activation::binder::imports::resources::host::lifecycle::verify_original(
            &self.lifetime,
            session,
        )
        .map_err(invalid)?;
        if session.resource_owner().map_err(invalid)? != self.owner
            || !session
                .own_services
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(p, &self.provider))
        {
            return Err(invalid(
                "Embedding Bound owner/provider changed; no adoption",
            ));
        }
        Ok(())
    }
    pub fn retain(
        self,
        pending: &mut super::super::activation::binder::imports::resources::host::lifecycle::Retained,
    ) -> Result<(), Error> {
        // Teardown may proceed after owner closure, but never transfer runtime
        // ownership to a different original or authenticated job.
        if !pending.matches_original_owner(&self.owner, &self.lifetime) {
            return Err(Error::OwnerChanged);
        }
        if let Some(runtime) = self.runtime {
            pending.retain_runtime(runtime)?;
        }
        Ok(())
    }
    pub fn finish(mut self, resources_clean: bool) -> Result<(), Error> {
        if !resources_clean {
            return Err(Error::Unavailable);
        }
        // States/leases must be disposed and all images logically closed first.
        // NODELETE code remains resident; close is not dlclose or proof of unload.
        if let Some(runtime) = self.runtime.as_mut() {
            runtime.close()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
